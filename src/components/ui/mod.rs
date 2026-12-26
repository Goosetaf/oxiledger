pub mod button;
mod button_link;
mod card;
mod chip;
mod confirm;
mod empty_state;
mod facts;
mod field;
mod heading;
pub mod icon;
mod icon_button;
mod icon_link;
pub mod input;
mod list;
mod list_detail;
pub mod metrics;
mod notice;
mod page;
mod page_header;
pub mod page_title;
mod select;
pub mod table;
mod text_area;
mod tone;

pub use button::Button;
pub use button_link::ButtonLink;
pub use card::Card;
pub use chip::Chip;
pub use confirm::Confirm;
pub use empty_state::EmptyState;
pub use facts::{Fact, Facts};
pub use field::Field;
pub use heading::Heading;
pub use icon::Icon;
pub use icon_button::IconButton;
pub use icon_link::IconLink;
pub use input::Input;
pub use list::{ListPanel, ListRow};
pub use list_detail::{DetailCard, DetailSection, ListDetail};
pub use metrics::{Metric, Metrics};
pub use notice::Notice;
pub use page::Page;
pub use page_header::PageHeader;
pub use page_title::PageTitle;
pub use select::Select;
pub use table::{Cell, Column, Row, Table};
pub use text_area::TextArea;
pub use tone::Tone;

const CONTROL: &str = "w-full min-w-0 min-h-12 rounded-md border-2 border-line bg-page px-3 \
    text-base font-medium text-t1 transition-colors placeholder:text-t3 enabled:hover:border-line-hover \
    user-invalid:border-neg aria-invalid:border-neg enabled:focus:border-sun focus:outline-offset-1 \
    disabled:bg-transparent disabled:text-t3";
