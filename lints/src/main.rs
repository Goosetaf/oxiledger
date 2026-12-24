use proc_macro2::{Span, TokenTree};
use std::path::Path;
use std::{fs, process::ExitCode};
use syn::ext::IdentExt;
use syn::parse::{ParseStream, Parser};
use syn::visit::{self, Visit};
use syn::{ItemMod, ItemUse, UseTree};

struct Boundary {
    depth: usize,
    violations: Vec<(Span, String)>,
}

impl Boundary {
    fn check(&mut self, path: &[String], span: Span) {
        let mut parts = path.iter().map(String::as_str).peekable();
        let depth = if parts.next_if_eq(&"crate").is_some() {
            0
        } else if parts.peek() == Some(&"super") {
            let mut depth = self.depth;
            while parts.next_if_eq(&"super").is_some() {
                depth = depth.saturating_sub(1);
            }
            depth
        } else if path.len() > 1 {
            0
        } else {
            return;
        };
        let forbidden = match (depth, parts.next()) {
            (0, Some("pages" | "layouts")) => true,
            (0, Some("components")) => domain(parts.next()),
            (1, name) => domain(name),
            _ => false,
        };
        if forbidden {
            self.violations.push((span, path.join("::")));
        }
    }

    fn import(&mut self, prefix: &mut Vec<String>, tree: &UseTree) {
        let (name, span) = match tree {
            UseTree::Group(group) => {
                for item in &group.items {
                    self.import(prefix, item);
                }
                return;
            }
            UseTree::Path(path) => {
                prefix.push(path.ident.unraw().to_string());
                self.import(prefix, &path.tree);
                prefix.pop();
                return;
            }
            UseTree::Name(name) => (name.ident.unraw().to_string(), name.ident.span()),
            UseTree::Rename(alias) => (alias.ident.unraw().to_string(), alias.ident.span()),
            UseTree::Glob(glob) => ("*".into(), glob.star_token.span),
        };
        prefix.push(name);
        self.check(prefix, span);
        prefix.pop();
    }

    fn macro_paths(&mut self, input: ParseStream) -> syn::Result<()> {
        while !input.is_empty() {
            if input.peek(syn::Ident::peek_any) && input.peek2(syn::Token![::]) {
                let first = syn::Ident::parse_any(input)?;
                let mut path = vec![first.unraw().to_string()];
                while input.peek(syn::Token![::]) && input.peek3(syn::Ident::peek_any) {
                    input.parse::<syn::Token![::]>()?;
                    path.push(syn::Ident::parse_any(input)?.unraw().to_string());
                }
                self.check(&path, first.span());
            } else if let TokenTree::Group(group) = input.parse()? {
                (|tokens: ParseStream| self.macro_paths(tokens)).parse2(group.stream())?;
            }
        }
        Ok(())
    }
}

fn domain(name: Option<&str>) -> bool {
    !matches!(name, None | Some("ui" | "self"))
}

impl<'ast> Visit<'ast> for Boundary {
    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        self.depth += 1;
        visit::visit_item_mod(self, module);
        self.depth -= 1;
    }

    fn visit_item_use(&mut self, item: &'ast ItemUse) {
        self.import(&mut Vec::new(), &item.tree);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let names: Vec<_> = path
            .segments
            .iter()
            .map(|s| s.ident.unraw().to_string())
            .collect();
        self.check(&names, path.segments[0].ident.span());
        visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        visit::visit_macro(self, mac);
        (|input: ParseStream| self.macro_paths(input))
            .parse2(mac.tokens.clone())
            .expect("macro token stream should be consumable");
    }
}

fn check_file(file: &Path, source: &str) -> syn::Result<Vec<(Span, String)>> {
    let mut boundary = Boundary {
        depth: file.strip_prefix("src").unwrap().components().count()
            - usize::from(file.ends_with("mod.rs")),
        violations: Vec::new(),
    };
    boundary.visit_file(&syn::parse_file(source)?);
    Ok(boundary.violations)
}

fn scan(dir: &Path) -> std::io::Result<bool> {
    let mut passed = true;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let file = entry.path();
        if entry.file_type()?.is_dir() {
            passed &= scan(&file)?;
        } else if file.extension().is_some_and(|ext| ext == "rs") {
            let source = fs::read_to_string(&file)?;
            let violations = check_file(&file, &source).map_err(|e| {
                std::io::Error::other(format!("{}:{}: {e}", file.display(), e.span().start().line))
            })?;
            for (span, path) in violations {
                eprintln!("{}:{}: error: core UI cannot depend on {path}. Pass data or children from the page, layout or domain component instead.", file.display(), span.start().line);
                passed = false;
            }
        }
    }
    Ok(passed)
}

fn main() -> std::io::Result<ExitCode> {
    Ok(if scan(Path::new("src/components/ui"))? {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn violations(file: &str, source: &str) -> Vec<String> {
        check_file(&Path::new("src/components/ui").join(file), source)
            .unwrap()
            .into_iter()
            .map(|(_, path)| path)
            .collect()
    }

    #[test]
    fn allows_ui_dependencies_and_unrelated_paths() {
        let source = r#"
            use crate::{components::ui::{Button, Tone}, Route};
            use super::{button::Kind, Heading};
            use super::super::ui::Card;
            use dioxus::prelude::*;
            use other::pages::Page;
            mod tests { use super::*; }
            fn view() { rsx! { crate::components::ui::Card { "crate::pages::Example" } } }
        "#;
        assert!(violations("button.rs", source).is_empty());
    }

    #[test]
    fn checks_each_branch_of_grouped_imports() {
        let source = r#"
            pub use crate::{
                components::{ui::Card, accounts::form::Form as AccountForm, future::*},
                layouts::app::AppFrame, pages,
            };
        "#;
        assert_eq!(
            violations("mod.rs", source),
            [
                "crate::components::accounts::form::Form",
                "crate::components::future::*",
                "crate::layouts::app::AppFrame",
                "crate::pages",
            ]
        );
    }

    #[test]
    fn resolves_relative_imports_from_files_and_inline_modules() {
        assert_eq!(
            violations("mod.rs", "use super::{ui::Card, auth::Panel};"),
            ["super::auth::Panel"]
        );
        assert_eq!(
            violations("input.rs", "use super::super::currency::Input;"),
            ["super::super::currency::Input"]
        );
        let source = "mod tests { use super::super::super::super::pages::Setup; }";
        assert_eq!(
            violations("form/mod.rs", source),
            ["super::super::super::super::pages::Setup"]
        );
        assert!(violations(
            "form/input.rs",
            "mod tests { use super::super::super::button::Kind; }"
        )
        .is_empty());
    }

    #[test]
    fn checks_types_expressions_and_rsx_paths() {
        let source = r#"
            fn view(page: Option<crate::pages::Setup>) {
                components::auth::redirect();
                rsx! { div { crate::layouts::app::AppFrame {} } }
            }
        "#;
        assert_eq!(
            violations("card.rs", source),
            [
                "crate::pages::Setup",
                "components::auth::redirect",
                "crate::layouts::app::AppFrame",
            ]
        );
    }
}
