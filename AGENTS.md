# Oxiledger

Oxiledger is a Rust-based personal economy app. The goal is to have a view of your entire economy, from day-to-day to investments and wealth. It's written as a fullstack Dioxus app (version in cargo.toml).

## Guidlines for writing code

If you are unsure of how to write this version of Dioxus, look up the docs to see what it looks like for the version currently used.

Default to writing no comments. Only write comments if they contain a link to an upstream issue or resource that describes the issue. Never write comments as justification for not doing things properly.

Aim for both type-driven and data-driven designs. Try to make invalid states unrepresentable, and use Rust's type system to full effect as you write the code. If you want to enforce a behaviour/state, ask yourself if it could instead be encoded in the type system, and pick that instead.

Try to encapsulate things *where it makes sense*. Keep things to modules channeling single responsiblity. If you have a method that only operates on a single type, try to keep it on that type.

## Designing Systems

When you write systems, channel both "yagni" and "measure twice, cut once". Aim for the simplest possible model that makes the correct behaviour unsurprising.

## Pull Requests

When opening or updating a pull request that changes the UI, **always** embed screenshots fo the change UI in the PR description at the bottom. These screenshots should show the before (if appropriate) and after, or just the new screen(s). Do not go overboard with screenshots, aim for as few as possible, that show the main changes and critical flows. Show it for both desktop and mobile. Add it under a `## Screenshots` section. Make sure the screenshots are not part of the feature branch, but instead can be pushed to a combined `docs/pr-screenshots` branch to hold all the screenshots. Verify the images load and refresh them after any visual changes.
