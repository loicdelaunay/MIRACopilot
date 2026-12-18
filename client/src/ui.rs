use super::{Page, Panel};
use gpui_kit::{
    assets::IconName as I,
    component::{
        Icon,
        input::{Input, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use mira_protocol::{Action, Progress, Signal, Telemetry};
const BG: u32 = 0x080f19;
const PANEL: u32 = 0x101e2c;
const RAISED: u32 = 0x182b3c;
const LINE: u32 = 0x23394b;
const INK: u32 = 0xe6f1fa;
const DIM: u32 = 0x9ab2c5;
const ICE: u32 = 0x75deff;
const MINT: u32 = 0x68e4c2;
const GOLD: u32 = 0xffc67c;
const LILAC: u32 = 0xbcb2ff;
const RED: u32 = 0xff8993;

fn row() -> Div {
    div().flex().flex_row().items_center().gap_2()
}
fn col() -> Div {
    div().flex().flex_col().gap_2()
}
fn card() -> Div {
    col()
        .min_w(px(0.))
        .rounded(px(22.))
        .p(px(19.))
        .gap(px(15.))
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgb(PANEL))
}
fn label(text: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(color))
        .child(text.into())
}
fn strong(text: impl Into<SharedString>, size: f32, color: u32) -> Div {
    label(text, size, color).font_weight(FontWeight::SEMIBOLD)
}
fn icon(name: I, size: f32, color: u32) -> Icon {
    Icon::new(name).size(px(size)).text_color(rgb(color))
}
fn cap(name: I, title: &'static str, tint: u32) -> Div {
    row()
        .gap_3()
        .child(icon(name, 21., tint))
        .child(strong(title, 18., INK))
}
fn tag(text: impl Into<SharedString>, color: u32) -> Div {
    row()
        .flex_shrink_0()
        .px_3()
        .py_1()
        .bg(rgba((color << 8) | 23))
        .rounded_full()
        .child(div().size(px(6.)).rounded_full().bg(rgb(color)))
        .child(strong(text, 12., color))
}
fn tint(s: Signal) -> u32 {
    match s {
        Signal::Standby => DIM,
        Signal::Ready => MINT,
        Signal::Moving => ICE,
        Signal::Engaged => LILAC,
        Signal::Support => GOLD,
        Signal::Sos => RED,
    }
}
fn button(
    cx: &Context<Panel>,
    id: impl Into<ElementId>,
    name: I,
    title: impl Into<SharedString>,
    tone: u32,
    filled: bool,
    f: impl Fn(&mut Panel, &mut Window, &mut Context<Panel>) + 'static,
) -> impl IntoElement {
    let fg = if filled { BG } else { tone };
    let text = title.into();
    row()
        .id(id)
        .flex_shrink_0()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .px(px(if text.is_empty() { 10. } else { 15. }))
        .h(px(38.))
        .bg(if filled { rgb(tone) } else { rgb(RAISED) })
        .hover(move |e| e.bg(rgb(if filled { INK } else { 0x2a455a })))
        .child(icon(name, 17., fg))
        .when(!text.is_empty(), |el| el.child(strong(text, 14., fg)))
        .on_click(cx.listener(move |p, _, win, cx| {
            p.error.clear();
            f(p, win, cx);
            cx.notify();
        }))
        .test_support()
}

impl Panel {
    fn header(&self, cx: &Context<Self>) -> Div {
        let mut nav = row().gap_1();
        let alerts = self
            .shared
            .squad
            .as_ref()
            .map(|s| {
                s.members
                    .iter()
                    .filter(|m| {
                        m.name != self.shared.me
                            && matches!(m.signal, Signal::Support | Signal::Sos)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let alert_color = if alerts.iter().any(|m| m.signal == Signal::Sos) {
            RED
        } else {
            GOLD
        };
        for (page, name, ico) in [
            (Page::Me, "Mon état", I::Activity),
            (Page::Squad, "Escouade", I::UsersRound),
            (Page::Orders, "Ordres", I::Flag),
        ] {
            let alert = page == Page::Squad && !alerts.is_empty();
            nav = nav.child(button(
                cx,
                name,
                if alert { I::Siren } else { ico },
                if alert {
                    format!("{name}  ·  {}", alerts.len())
                } else {
                    name.into()
                },
                if alert {
                    alert_color
                } else if page == self.page {
                    ICE
                } else {
                    DIM
                },
                page == self.page,
                move |p, _, _| p.page = page,
            ));
        }
        let status = if self.demo {
            tag("Démo", GOLD)
        } else if let Some(s) = &self.shared.squad {
            tag(format!("{}  ·  {}", s.room, s.members.len()), MINT)
        } else {
            tag("Hors ligne", DIM)
        };
        row()
            .w_full()
            .h(px(76.))
            .flex_shrink_0()
            .px(px(28.))
            .justify_between()
            .bg(rgb(0x0d1825))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                row()
                    .gap_3()
                    .child(
                        Icon::empty()
                            .data(include_bytes!("mark.svg"))
                            .size(px(43.))
                            .text_color(rgb(ICE)),
                    )
                    .child(strong("MIRA", 23., INK).font_weight(FontWeight::BOLD))
                    .child(label("COPILOT", 12., DIM)),
            )
            .child(nav)
            .child(
                row()
                    .gap_2()
                    .child(status)
                    .when(self.sharing, |v| {
                        v.child(button(
                            cx,
                            "stop-live",
                            I::Radio,
                            "Stop",
                            RED,
                            false,
                            |p, _, _| p.stop_sharing(),
                        ))
                    })
                    .child(button(
                        cx,
                        "settings",
                        I::Settings,
                        if self.demo { "Configurer" } else { "" },
                        ICE,
                        self.page == Page::Settings,
                        |p, _, _| p.page = Page::Settings,
                    )),
            )
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        let mut bar = row()
            .justify_center()
            .w_full()
            .flex_shrink_0()
            .py_4()
            .border_t_1()
            .border_color(rgb(LINE))
            .bg(rgb(0x0d1825));
        if let Some(s) = &self.shared.squad {
            let mine = s.member(&self.shared.me).map(|m| m.signal);
            bar = bar.child(strong("Mon statut", 14., DIM).mr_2());
            for (signal, ico) in Signal::ALL.into_iter().zip([
                I::CircleDot,
                I::Check,
                I::Navigation,
                I::Crosshair,
                I::LifeBuoy,
                I::Siren,
            ]) {
                bar = bar.child(button(
                    cx,
                    signal.label(),
                    ico,
                    signal.label(),
                    tint(signal),
                    Some(signal) == mine,
                    move |p, _, _| p.act(Action::Report { signal }),
                ));
            }
        } else {
            bar = bar
                .child(label(
                    if self.shared.status.is_empty() {
                        "Aucune escouade connectée"
                    } else {
                        &self.shared.status
                    }
                    .to_owned(),
                    14.,
                    DIM,
                ))
                .child(button(
                    cx,
                    "join-footer",
                    I::Users,
                    "Connexion",
                    ICE,
                    false,
                    |p, _, _| p.page = Page::Settings,
                ));
        }
        bar
    }
    fn banner(&self, cx: &Context<Self>) -> Option<Div> {
        let s = self.shared.squad.as_ref()?;
        let order = s.member(&self.shared.me)?.order.as_ref()?;
        let (id, from) = (order.id, order.progress);
        if from == Progress::Done {
            return None;
        }
        let color = if from == Progress::Sent { GOLD } else { MINT };
        Some(
            row()
                .w_full()
                .flex_shrink_0()
                .px(px(30.))
                .py_2()
                .bg(rgba((color << 8) | 20))
                .gap_4()
                .child(icon(I::Flag, 19., color))
                .child(strong("Mon ordre", 14., color))
                .child(strong(order.text.clone(), 16., INK).flex_1())
                .child(button(
                    cx,
                    ("ack", id as usize),
                    I::Check,
                    if from == Progress::Sent {
                        "Accuser réception"
                    } else {
                        "Terminer"
                    },
                    color,
                    true,
                    move |p, _, _| p.act(Action::Advance { id, from }),
                )),
        )
    }

    fn gauge(&self, key: &'static str, title: &'static str, ico: I, tone: u32) -> Div {
        let level = self.readings.level(key);
        let shade = match level {
            Some(n) if n < 0.2 => RED,
            Some(n) if n < 0.4 => GOLD,
            _ => tone,
        };
        col()
            .gap_2()
            .w_full()
            .child(
                row()
                    .child(icon(ico, 17., shade))
                    .child(label(title, 15., INK).flex_1())
                    .child(strong(
                        self.readings.value(key),
                        16.,
                        if level.is_some() { shade } else { DIM },
                    )),
            )
            .child(
                div()
                    .w_full()
                    .h(px(7.))
                    .bg(rgb(0x284053))
                    .rounded_full()
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .w(relative(level.unwrap_or(0.)))
                            .bg(rgb(shade)),
                    ),
            )
    }
    fn metric(&self, key: &str, title: &'static str, ico: I, color: u32) -> Div {
        col()
            .gap_1()
            .flex_1()
            .min_w(px(0.))
            .child(
                row()
                    .child(icon(ico, 16., color))
                    .child(label(title, 13., DIM)),
            )
            .child(strong(self.readings.value(key), 21., INK).truncate())
    }
    fn personal(&self, cx: &Context<Self>) -> Div {
        let data = &self.readings;
        let mut body = col().gap(px(15.));
        let title = if data.values.contains_key("player_name") {
            data.value("player_name")
        } else {
            "Mon état".into()
        };
        let mut head = row().gap_4().child(strong(title, 30., INK));
        if data.values.contains_key("location") {
            head = head.child(icon(I::MapPin, 18., ICE)).child(label(
                format!(
                    "{}   /   {}",
                    data.value("location_system"),
                    data.value("location")
                ),
                16.,
                DIM,
            ));
        }
        head = head.child(div().flex_1());
        if self.game.is_none() && !self.demo {
            head = head.child(button(
                cx,
                "connect-sc",
                I::Plug,
                "Connecter le jeu",
                ICE,
                true,
                |p, _, _| p.page = Page::Settings,
            ));
        } else {
            head = head
                .child(icon(
                    if self.sharing {
                        I::Radio
                    } else {
                        I::LockKeyhole
                    },
                    15.,
                    DIM,
                ))
                .child(label(
                    if self.sharing {
                        "Partage activé"
                    } else {
                        "Sur ce PC uniquement"
                    },
                    13.,
                    DIM,
                ))
                .child(tag(
                    data.status,
                    if self.demo {
                        GOLD
                    } else if data.status == "Jeu connecté" {
                        MINT
                    } else {
                        GOLD
                    },
                ));
        }
        body = body.child(head);
        let vitals = card()
            .flex_1()
            .child(cap(I::HeartPulse, "Signes vitaux", MINT))
            .child(
                row()
                    .gap_3()
                    .child(self.metric("heart_rate", "Pouls", I::Activity, MINT))
                    .child(self.metric("body_temp", "Température", I::Thermometer, GOLD)),
            )
            .child(self.gauge("health", "Santé", I::Heart, MINT))
            .child(self.gauge("oxygen", "Oxygène", I::Wind, ICE))
            .child(self.gauge("hunger", "Nutrition", I::Apple, GOLD))
            .child(self.gauge("thirst", "Hydratation", I::Droplets, LILAC));
        let ship = card()
            .flex_1()
            .flex_grow(1.45)
            .child(
                row()
                    .justify_between()
                    .child(cap(I::Rocket, "Vaisseau", ICE))
                    .child(strong(data.value("veh_name"), 16., ICE).truncate()),
            )
            .child(
                row()
                    .flex_1()
                    .gap_4()
                    .child(
                        col()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .min_w(px(0.))
                            .child(
                                Icon::empty()
                                    .data(include_bytes!("ship.svg"))
                                    .size(px(225.))
                                    .text_color(rgb(ICE)),
                            )
                            .child(tag(data.value("master_mode"), ICE)),
                    )
                    .child(
                        col()
                            .flex_1()
                            .gap(px(20.))
                            .child(self.gauge("shields", "Boucliers", I::Shield, ICE))
                            .child(self.gauge("hull", "Coque", I::ShieldHalf, MINT))
                            .child(self.gauge("h2_fuel", "Hydrogène", I::Fuel, GOLD))
                            .child(self.gauge("qt_fuel", "Quantique", I::Zap, LILAC)),
                    ),
            );
        body = body
            .child(div().flex().gap_4().child(vitals).child(ship))
            .child(
                card().child(
                    row()
                        .gap_4()
                        .child(self.metric("speed", "Vitesse", I::Gauge, ICE))
                        .child(self.metric("alt", "Altitude", I::MoveUpRight, ICE))
                        .child(self.metric("heading", "Cap", I::Compass, ICE))
                        .child(self.metric("gravity", "Gravité", I::Orbit, MINT))
                        .child(self.metric("ext_temp", "Extérieur", I::Thermometer, GOLD))
                        .child(self.metric("crime_stat", "CrimeStat", I::ShieldCheck, LILAC)),
                ),
            );
        let mut details = col().gap_3().child(
            row()
                .justify_between()
                .child(label(
                    format!("{} mesures disponibles", data.values.len()),
                    14.,
                    DIM,
                ))
                .child(button(
                    cx,
                    "details",
                    if self.details {
                        I::ChevronUp
                    } else {
                        I::ChevronDown
                    },
                    if self.details {
                        "Réduire"
                    } else {
                        "Toutes les mesures"
                    },
                    ICE,
                    false,
                    |p, _, _| p.details = !p.details,
                )),
        );
        if self.details {
            for field in sc_field_catalog::FIELDS {
                if let Some((text, _)) = data.values.get(field.id) {
                    details = details.child(
                        row()
                            .border_b_1()
                            .border_color(rgb(LINE))
                            .pb_2()
                            .child(
                                label(field.long_label.unwrap_or(field.label), 14., INK).flex_1(),
                            )
                            .child(label(field.id, 13., DIM).flex_1())
                            .child(strong(text.clone(), 15., ICE).flex_1()),
                    );
                }
            }
        }
        body.child(details)
    }
}

impl Panel {
    fn team(&self, cx: &Context<Self>) -> Div {
        let Some(squad) = &self.shared.squad else {
            return card()
                .child(cap(I::UsersRound, "Rejoindre une escouade", ICE))
                .child(label(
                    "Utilisez votre clé personnelle et choisissez un espace dans les réglages.",
                    16.,
                    DIM,
                ))
                .child(button(
                    cx,
                    "open-settings",
                    I::Settings,
                    "Configurer la connexion",
                    ICE,
                    true,
                    |p, _, _| p.page = Page::Settings,
                ));
        };
        let orders = self.page == Page::Orders;
        let leader = squad.leader == self.shared.me;
        let mut page = col().gap_4().child(
            row()
                .gap_4()
                .child(strong(
                    if orders {
                        "Ordres".into()
                    } else {
                        squad.room.clone()
                    },
                    29.,
                    INK,
                ))
                .child(tag(format!("{} en ligne", squad.members.len()), MINT))
                .child(div().flex_1())
                .child(icon(I::ChevronsUp, 18., GOLD))
                .child(label(format!("Chef  •  {}", squad.leader), 15., GOLD)),
        );
        if !orders {
            let mine = squad
                .member(&self.shared.me)
                .and_then(|m| m.telemetry.as_ref());
            page = page.child(self.share_controls(cx, mine));
            page = page.child(
                card().child(
                    row()
                        .gap_4()
                        .child(
                            col()
                                .flex_1()
                                .child(cap(I::Activity, "Mon état", ICE))
                                .child(label("Mesures locales", 13., DIM)),
                        )
                        .child(self.metric("health", "Santé", I::Heart, MINT))
                        .child(self.metric("oxygen", "Oxygène", I::Wind, ICE))
                        .child(self.metric("hull", "Coque", I::ShieldHalf, MINT))
                        .child(self.metric("shields", "Boucliers", I::Shield, ICE))
                        .child(self.metric("h2_fuel", "Hydrogène", I::Fuel, GOLD))
                        .child(self.metric("qt_fuel", "Quantique", I::Zap, LILAC)),
                ),
            );
        } else if leader {
            let mut targets = row().flex_wrap().child(button(
                cx,
                "target-all",
                I::UsersRound,
                "Tous sauf moi",
                ICE,
                self.target.is_none(),
                |p, _, _| p.target = None,
            ));
            for (i, m) in squad.members.iter().enumerate() {
                let name = m.name.clone();
                targets = targets.child(button(
                    cx,
                    ("target", i),
                    I::UserRound,
                    name.clone(),
                    ICE,
                    self.target.as_ref() == Some(&name),
                    move |p, _, _| p.target = Some(name.clone()),
                ));
            }
            let mut quick = row().flex_wrap();
            for (i, text) in [
                "Se regrouper",
                "Tenir la position",
                "Couvrir le repli",
                "Porter assistance",
            ]
            .into_iter()
            .enumerate()
            {
                quick = quick.child(button(
                    cx,
                    ("preset", i),
                    I::ArrowUpRight,
                    text,
                    DIM,
                    false,
                    move |p, w, cx| p.directive.update(cx, |v, cx| v.set_value(text, w, cx)),
                ));
            }
            page=page.child(card().child(cap(I::Send,"Nouvelle directive",ICE))
                .child(targets).child(quick)
                .child(row().gap_3().child(div().flex_1().child(Input::new(&self.directive)))
                    .child(button(cx,"send",I::SendHorizontal,"Transmettre",ICE,true,|p,w,cx|{
                        let text=p.directive.read(cx).value().trim().to_owned();
                        if text.is_empty() || text.chars().count()>160{p.error="Directive attendue • 1 à 160 caractères".into();return}
                        p.act(Action::Assign{target:p.target.clone(),text});
                        if p.error.is_empty(){p.directive.update(cx,|i,cx|i.set_value("",w,cx));}
                    })))
                .child(label("Un nouvel ordre remplace la directive précédente des destinataires connectés.",13.,DIM)));
        } else {
            page=page.child(label("Le chef transmet les directives. Confirmez votre ordre dans le bandeau pour signaler votre progression.",15.,DIM));
        }
        let mut list = col().gap_2().child(
            row()
                .px_4()
                .pb_1()
                .child(label("ÉQUIPIER", 12., DIM).w(px(180.)))
                .child(label("STATUT DÉCLARÉ", 12., DIM).w(px(156.)))
                .child(label("DIRECTIVE", 12., DIM).flex_1())
                .child(label("SUIVI", 12., DIM).w(px(if leader { 165. } else { 120. }))),
        );
        let mut members = squad.members.iter().collect::<Vec<_>>();
        members.sort_by_key(|m| match m.signal {
            Signal::Sos => 0,
            Signal::Support => 1,
            _ if m.name == self.shared.me => 2,
            _ => 3,
        });
        for (i, m) in members.into_iter().enumerate() {
            let color = tint(m.signal);
            let name = m.name.clone();
            let mine = m.name == self.shared.me;
            let mut line = row()
                .w_full()
                .rounded(px(18.))
                .border_1()
                .border_color(rgb(if matches!(m.signal, Signal::Sos | Signal::Support) {
                    color
                } else {
                    LINE
                }))
                .bg(rgb(PANEL))
                .p_4()
                .child(
                    row()
                        .w(px(180.))
                        .child(icon(
                            if name == squad.leader {
                                I::ChevronsUp
                            } else {
                                I::UserRound
                            },
                            18.,
                            if name == squad.leader { GOLD } else { DIM },
                        ))
                        .child(strong(name.clone(), 16., INK).truncate())
                        .when(mine, |e| e.child(label("Moi", 12., ICE))),
                )
                .child(row().w(px(156.)).child(tag(m.signal.label(), color)));
            if let Some(o) = &m.order {
                let id = o.id;
                line = line.child(label(o.text.clone(), 15., INK).flex_1()).child(
                    strong(
                        o.progress.label(),
                        14.,
                        match o.progress {
                            Progress::Sent => GOLD,
                            Progress::Accepted => ICE,
                            Progress::Done => MINT,
                        },
                    )
                    .w(px(110.)),
                );
                if leader {
                    line = line.child(button(
                        cx,
                        ("cancel", i),
                        I::X,
                        "",
                        RED,
                        false,
                        move |p, _, _| p.act(Action::Cancel { id }),
                    ));
                }
            } else {
                line = line.child(label("Aucune directive", 14., DIM).flex_1());
                if leader {
                    line = line.child(button(
                        cx,
                        ("assign", i),
                        I::Flag,
                        "Donner un ordre",
                        ICE,
                        false,
                        move |p, _, _| {
                            p.target = Some(name.clone());
                            p.page = Page::Orders;
                        },
                    ));
                }
            }
            list = if orders {
                list.child(line)
            } else {
                list.child(
                    col()
                        .gap_0()
                        .rounded(px(18.))
                        .bg(rgb(PANEL))
                        .child(line)
                        .child(telemetry_row(m.telemetry.as_ref())),
                )
            };
        }
        page.child(list)
    }

    fn settings(&self, cx: &Context<Self>) -> Div {
        let field = |title: &'static str, input: &Entity<InputState>| {
            col()
                .child(strong(title, 14., INK))
                .child(Input::new(input))
        };
        let mut local=card().flex_1().child(cap(I::Radio,"Star Citizen",ICE))
            .child(label("Activez Game Telemetry dans Options › Comms, FOIP, VR & Head Tracking, puis copiez la phrase du jeu.",15.,DIM))
            .child(field("Phrase de télémétrie",&self.phrase))
            .child(label("Lecture seule sur 127.0.0.1:2942. Le partage est facultatif dans Escouade.",14.,DIM))
            .child(row().child(button(cx,"attach",I::Plug,"Connecter le jeu",ICE,true,Panel::attach))
                .when(self.game.is_some(),|e|e.child(button(cx,"stop-game",I::Unplug,"Arrêter",RED,false,|p,_,_|{p.stop_sharing();p.game=None;p.readings=Default::default();}))));
        if self.game.is_some() {
            local = local.child(row().child(tag(self.readings.status, ICE)));
        }
        let mut remote = card()
            .flex_1()
            .child(cap(I::UsersRound, "Serveur d’escouade", MINT))
            .child(
                row()
                    .child(button(
                        cx,
                        "offline",
                        I::Unplug,
                        "Hors ligne",
                        DIM,
                        false,
                        |p, _, _| {
                            p.offline();
                            p.page = Page::Me;
                        },
                    ))
                    .when(self.account.is_some(), |r| {
                        r.child(button(
                            cx,
                            "logout",
                            I::LockKeyhole,
                            "Déconnexion",
                            RED,
                            false,
                            |p, _, _| {
                                p.offline();
                                p.account = None;
                            },
                        ))
                    }),
            );
        if let Some(account) = &self.account {
            remote = remote
                .child(strong(
                    format!("{}  •  Mes espaces", account.name),
                    18.,
                    INK,
                ))
                .child(label(account.url.clone(), 14., DIM));
            if account.created {
                remote = remote
                    .child(label(
                        "Sauvegardez votre clé avant de quitter cette session.",
                        14.,
                        GOLD,
                    ))
                    .child(button(
                        cx,
                        "copy-key",
                        I::LockKeyhole,
                        "Copier ma clé",
                        GOLD,
                        false,
                        |p, _, cx| {
                            if let Some(a) = &p.account {
                                cx.write_to_clipboard(ClipboardItem::new_string(a.key.clone()));
                            }
                        },
                    ));
            }
            for (index, room) in account.rooms.iter().enumerate() {
                let name = room.clone();
                let active = self.shared.squad.as_ref().is_some_and(|s| s.room == *room);
                remote = remote.child(button(
                    cx,
                    ("space", index),
                    I::UsersRound,
                    room.clone(),
                    MINT,
                    active,
                    move |p, _, _| {
                        if !active {
                            p.select_room(name.clone());
                        }
                    },
                ));
            }
            remote = remote.child(button(
                cx,
                "reload-spaces",
                I::RadioTower,
                "Quitter et actualiser la liste",
                ICE,
                false,
                |p, _, _| p.select_room(String::new()),
            ));
        } else {
            remote = remote
                .child(field("Adresse WebSocket", &self.url))
                .child(
                    row()
                        .child(button(
                            cx,
                            "login-mode",
                            I::UserRound,
                            "Connexion",
                            ICE,
                            !self.register,
                            |p, _, _| p.register = false,
                        ))
                        .child(button(
                            cx,
                            "register-mode",
                            I::UsersRound,
                            "Inscription",
                            MINT,
                            self.register,
                            |p, _, _| p.register = true,
                        )),
                )
                .child(if self.register {
                    field("Pseudo", &self.nickname)
                } else {
                    field("Clé personnelle", &self.key)
                })
                .child(button(
                    cx,
                    "join",
                    I::RadioTower,
                    if self.register {
                        "Créer mon compte"
                    } else {
                        "Afficher mes espaces"
                    },
                    MINT,
                    true,
                    Panel::join,
                ));
        }
        if !self.demo && !self.shared.status.is_empty() {
            remote = remote.child(label(
                self.shared.status.clone(),
                14.,
                if self.account.is_some() { MINT } else { GOLD },
            ));
        }
        col().gap_4().child(row().child(strong("Connexions",29.,INK)).child(div().flex_1())
            .child(button(cx,"demo",I::Orbit,if self.demo{"Quitter la démo"}else{"Essayer la démo hors ligne"},GOLD,false,|p,_,_|{p.simulate(!p.demo);p.page=Page::Me;})))
            .child(div().flex().gap_4().child(local).child(remote))
            .child(card().child(row().child(strong(format!("MIRA Copilot  v{}",mira_protocol::VERSION),16.,INK))
                .child(div().flex_1()).child(button(cx,"auto-update",I::Orbit,if self.auto_update{"Mises à jour automatiques • Oui"}else{"Mises à jour automatiques • Non"},ICE,self.auto_update,|p,_,_|{
                    p.auto_update=!p.auto_update;
                    if let Some(db)=&p.prefs {let _=db.set("auto_update",if p.auto_update{"on"}else{"off"});}
                })).when(!self.update_state.busy() && !matches!(self.update_state,crate::update::State::Ready(..)), |r|r.child(button(cx,"check-update",I::Check,"Vérifier",MINT,false,|p,_,_|{
                    if !cfg!(test){p.updater=Some(crate::update::start(&p.runtime));p.update_state=crate::update::State::Checking;}
                })))).child(label(self.update_state.label(),14.,DIM)))
            .child(label("Les identifiants restent en mémoire pour la session. Le serveur reçoit votre pseudo MIRA, vos statuts, les mesures que vous choisissez de partager et vos ordres. La démo coupe les deux connexions.",14.,DIM))
            .child(label("MIRA Copilot  •  Projet indépendant, gratuit et non officiel, sans affiliation ni assistance de RSI ou de Cloud Imperium Games.",13.,DIM))
    }
}
impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.page {
            Page::Me => self.personal(cx),
            Page::Squad | Page::Orders => self.team(cx),
            Page::Settings => self.settings(cx),
        };
        let mut root = col()
            .gap_0()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .font_family("Segoe UI")
            .child(self.header(cx));
        if matches!(self.update_state, crate::update::State::Ready(..)) {
            root = root.child(
                row()
                    .px_4()
                    .child(label(self.update_state.label(), 14., MINT))
                    .child(button(
                        cx,
                        "restart",
                        I::Orbit,
                        "Redémarrer",
                        ICE,
                        false,
                        |p, _, cx| {
                            if let crate::update::State::Ready(_, path) = &p.update_state {
                                match std::process::Command::new(path).spawn() {
                                    Ok(_) => cx.quit(),
                                    Err(e) => p.error = e.to_string(),
                                }
                            }
                        },
                    )),
            );
        }
        if let Some(banner) = self.banner(cx) {
            root = root.child(banner);
        }
        let error = if self.error.is_empty()
            && self.shared.squad.is_some()
            && self.shared.status != "En ligne"
            && !self.demo
        {
            &self.shared.status
        } else {
            &self.error
        };
        if !error.is_empty() {
            root = root.child(strong(error.clone(), 15., RED).px_6().py_2());
        }
        root.child(
            div()
                .id(("page", self.page as usize))
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .px(px(30.))
                .py(px(15.))
                .child(body),
        )
        .child(self.footer(cx))
    }
}

impl Panel {
    fn share_controls(&self, cx: &Context<Self>, mine: Option<&Telemetry>) -> Div {
        let mut controls = col().gap_3();
        if self.sharing {
            let state = if self.demo {
                "Simulation locale • aucune transmission"
            } else if mine.is_some() {
                "En direct avec les membres de cet espace"
            } else {
                "Partage activé • en attente des mesures"
            };
            return controls.child(row().child(tag(state, MINT)).child(div().flex_1()).child(
                button(
                    cx,
                    "stop-share",
                    I::Radio,
                    "Arrêter le partage",
                    RED,
                    false,
                    |p, _, _| p.stop_sharing(),
                ),
            ));
        }
        if self.consent_open {
            let room = self
                .shared
                .squad
                .as_ref()
                .map(|s| s.room.as_str())
                .unwrap_or_default();
            return card().child(cap(I::RadioTower,"Partager pour cette connexion ?",ICE))
                .child(label(format!("Le serveur et tous les membres présents ou futurs de « {room} » verront votre santé, oxygène, pouls, nutrition, hydratation, vaisseau, vitesse, coque, boucliers et carburants. Le serveur ne conserve que la dernière mesure en mémoire."),15.,INK))
                .child(label(if self.demo{"Démo hors ligne • seuls des exemples fictifs seront affichés."}else{"Vous pouvez arrêter à tout moment. Une reconnexion désactive le partage."},14.,DIM))
                .child(row().child(button(cx,"confirm-share",I::Check,"J’accepte de partager",MINT,true,|p,_,_|{
                    p.consent_open=false;
                    p.sharing=true;
                    p.publish_sample();
                })).child(button(cx,"cancel-share",I::X,"Garder privé",DIM,false,|p,_,_|p.stop_sharing())));
        }
        controls = controls.child(
            row()
                .child(icon(I::LockKeyhole, 16., DIM))
                .child(label("Votre télémétrie reste privée", 15., DIM))
                .child(div().flex_1())
                .child(if self.demo || self.game.is_some() {
                    button(
                        cx,
                        "share",
                        I::Radio,
                        "Partager ma télémétrie",
                        ICE,
                        true,
                        |p, _, _| p.consent_open = true,
                    )
                    .into_any_element()
                } else {
                    button(
                        cx,
                        "setup-game",
                        I::Plug,
                        "Connecter le jeu",
                        ICE,
                        true,
                        |p, _, _| p.page = Page::Settings,
                    )
                    .into_any_element()
                }),
        );
        controls
    }
}

fn telemetry_row(sample: Option<&Telemetry>) -> Div {
    let base = row().px_4().py_3().gap_3();
    let Some(t) = sample else {
        return base.child(icon(I::LockKeyhole, 14., DIM)).child(label(
            "Aucune télémétrie partagée",
            13.,
            DIM,
        ));
    };
    let mut line = base
        .child(
            col()
                .w(px(150.))
                .gap_1()
                .child(
                    strong(
                        t.ship.clone().unwrap_or_else(|| "Vaisseau —".into()),
                        15.,
                        ICE,
                    )
                    .truncate(),
                )
                .child(label(
                    t.speed_ms
                        .map(|v| format!("{v} m/s"))
                        .unwrap_or_else(|| "Vitesse —".into()),
                    13.,
                    DIM,
                )),
        )
        .child(
            col()
                .w(px(55.))
                .gap_1()
                .child(label("BPM", 12., DIM))
                .child(strong(
                    t.bpm.map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                    14.,
                    MINT,
                )),
        );
    for (name, value, color) in [
        ("Santé", t.health, MINT),
        ("O₂", t.oxygen, ICE),
        ("Nutrition", t.nutrition, GOLD),
        ("Hydrat.", t.hydration, LILAC),
        ("Coque", t.hull, MINT),
        ("Boucliers", t.shields, ICE),
        ("H₂", t.hydrogen, GOLD),
        ("Quant.", t.quantum, LILAC),
    ] {
        let tint = match value {
            None => DIM,
            Some(0..=20) => RED,
            Some(21..=40) => GOLD,
            _ => color,
        };
        line = line.child(
            col()
                .gap_1()
                .flex_1()
                .min_w(px(0.))
                .child(label(name, 12., DIM).truncate())
                .child(strong(
                    value
                        .map(|v| format!("{v} %"))
                        .unwrap_or_else(|| "—".into()),
                    15.,
                    tint,
                ))
                .child(
                    div().w_full().h(px(4.)).rounded_full().bg(rgb(LINE)).child(
                        div()
                            .w(relative(value.unwrap_or_default() as f32 / 100.))
                            .h_full()
                            .bg(rgb(tint))
                            .rounded_full(),
                    ),
                ),
        );
    }
    line
}
