use super::balance_panel::Balance;
use dioxus::prelude::*;

const FACE: &str = "#C8622C";
const EDGE: &str = "#86381A";
const LIMB: &str = "#A64B20";
const SHINE: &str = "#E38A54";
const COIN: &str = "#FFD976";
const COIN_SIDE: &str = "#E0A21A";
const COIN_RIM: &str = "#B37B00";

const FULL_STACK: f64 = 5.0;
const LEAN: &str = "transition-transform duration-900 ease-settle";

#[component]
pub fn Crab(balance: Balance) -> Element {
    let balanced = balance.is_balanced();
    let totals = balance.totals();
    let (debit, credit) = totals.unwrap_or_default();
    let mut was_unbalanced = use_signal(|| false);
    use_effect(use_reactive!(|balanced| {
        if !balanced {
            was_unbalanced.set(true);
        }
    }));

    let larger = debit.max(credit).max(1) as f64;
    let coins = |amount: i64| match amount {
        ..=0 => 0,
        _ => (amount as f64 / larger * FULL_STACK).round().max(1.0) as u32,
    };
    let tilt = ((debit - credit) as f64 / larger * 30.0).clamp(-12.0, 12.0);
    let glance = match debit.cmp(&credit) {
        std::cmp::Ordering::Less => 2.5,
        std::cmp::Ordering::Equal => 0.0,
        std::cmp::Ordering::Greater => -2.5,
    };
    let mouth = if balanced {
        "M168 160Q180 172 192 160"
    } else if totals == Some((0, 0)) {
        "M171 164Q180 164 189 164"
    } else {
        "M169 168Q180 158 191 168"
    };

    rsx! {
        svg {
            class: "w-full max-w-sm mx-auto overflow-visible",
            view_box: "26 26 308 202",
            "aria-hidden": "true",
            ellipse { class: "fill-page/55", cx: "180", cy: "219", rx: "116", ry: "8" }
            g { class: if balanced && was_unbalanced() { "animate-shuffle" },
                g {
                    class: LEAN,
                    style: "transform-origin: 180px 214px; transform: rotate({-tilt / 4.0}deg)",
                    Limbs { coins: coins(debit), tilt }
                    g { transform: "matrix(-1 0 0 1 360 0)",
                        Limbs { coins: coins(credit), tilt: -tilt }
                    }
                    rect { fill: EDGE, x: "110", y: "112", width: "140", height: "86", rx: "40" }
                    rect { fill: FACE, x: "110", y: "103", width: "140", height: "86", rx: "40" }
                    rect { fill: SHINE, opacity: ".5", x: "132", y: "113", width: "52", height: "12", rx: "6" }
                    circle { fill: LIMB, cx: "226", cy: "127", r: "5" }
                    circle { fill: LIMB, cx: "215", cy: "142", r: "3" }
                    g { class: LEAN, style: "transform: translateX({glance}px)",
                        circle { class: "fill-dk", cx: "160", cy: "144", r: "7" }
                        circle { class: "fill-dk", cx: "200", cy: "144", r: "7" }
                        circle { class: "fill-white", cx: "162.2", cy: "141.8", r: "2.2" }
                        circle { class: "fill-white", cx: "202.2", cy: "141.8", r: "2.2" }
                        path {
                            class: "stroke-dk",
                            fill: "none",
                            stroke_width: "4",
                            stroke_linecap: "round",
                            d: mouth,
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Limbs(coins: u32, tilt: f64) -> Element {
    rsx! {
        path {
            fill: "none",
            stroke: EDGE,
            stroke_width: "10",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            d: "M124 174 103 190 97 210M140 182 121 198 119 213M158 186 145 202 148 215",
        }
        g {
            class: LEAN,
            style: "transform-origin: 130px 150px; transform: rotate({-tilt}deg)",
            path {
                fill: "none",
                stroke: LIMB,
                stroke_width: "16",
                stroke_linecap: "round",
                d: "M136 152C100 152 79 136 69 110",
            }
            g {
                class: LEAN,
                style: "transform-origin: 62px 90px; transform: rotate({tilt}deg)",
                for coin in 0..coins {
                    g { transform: "translate(0 {70 - 6 * coin as i32})",
                        path { fill: COIN_SIDE, d: "M36-6V0A26 7 0 0 0 88 0V-6Z" }
                        path { fill: "none", stroke: COIN_RIM, stroke_width: "1.2", d: "M36 0A26 7 0 0 0 88 0" }
                        ellipse { fill: COIN, cx: "62", cy: "-6", rx: "26", ry: "7" }
                        ellipse { fill: "none", stroke: COIN_SIDE, stroke_width: "1.6", opacity: ".6", cx: "62", cy: "-6", rx: "19", ry: "4.5" }
                    }
                }
                path { fill: EDGE, d: "M54.5 93.3 43.3 77.9A26 26 0 1 1 36.1 97.8Z" }
                path { fill: FACE, d: "M54.5 87.3 43.3 71.9A26 26 0 1 1 36.1 91.8Z" }
                circle { fill: SHINE, opacity: ".6", cx: "70", cy: "101", r: "4.5" }
            }
        }
    }
}
