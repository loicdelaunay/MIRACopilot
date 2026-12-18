use crate::{game::Readings, link::Link};
use mira_protocol::{Member, Order, Progress, Signal, Squad, Telemetry};

pub fn link() -> Link {
    let members = [
        (
            "Vega",
            Signal::Ready,
            Some(("Tenir le point de ralliement", Progress::Sent)),
        ),
        (
            "Orion",
            Signal::Moving,
            Some(("Sécuriser le hangar 04", Progress::Accepted)),
        ),
        (
            "Nova",
            Signal::Support,
            Some(("Couvrir la sortie nord", Progress::Sent)),
        ),
        (
            "Atlas",
            Signal::Engaged,
            Some(("Escorter le convoi", Progress::Accepted)),
        ),
        ("Echo", Signal::Ready, None),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (name, signal, order))| Member {
        name: name.into(),
        signal,
        telemetry: match i {
            1 | 2 | 3 => Some(Telemetry {
                ship: Some(["Vanguard Warden", "Cutlass Black", "Gladius"][i - 1].into()),
                speed_ms: Some([184, 0, 320][i - 1]),
                bpm: Some([78, 126, 97][i - 1]),
                health: Some([94, 31, 96][i - 1]),
                oxygen: Some([100, 64, 90][i - 1]),
                nutrition: Some(78),
                hydration: Some(86),
                hull: Some([94, 36, 81][i - 1]),
                shields: Some([100, 0, 38][i - 1]),
                hydrogen: Some([28, 57, 79][i - 1]),
                quantum: Some([75, 18, 64][i - 1]),
            }),
            _ => None,
        },
        order: order.map(|(text, progress)| Order {
            id: i as i64,
            text: text.into(),
            progress,
        }),
    })
    .collect();
    Link {
        registered: false,
        me: "Vega".into(),
        status: "Simulation locale".into(),
        commands: None,
        telemetry: None,
        squad: Some(Squad {
            room: "Horizon".into(),
            leader: "Vega".into(),
            members,
        }),
    }
}
pub fn readings(t: f32) -> Readings {
    let mut r = Readings {
        status: "Démonstration",
        ship: Some("Anvil Arrow".into()),
        bpm: Some((74. + 3. * (t * 0.7).sin()).round() as u16),
        speed_ms: Some((215. + 5. * (t * 0.4).sin()).round() as u32),
        ..Default::default()
    };
    for (id, text) in [
        ("location", "Port Tressler"),
        ("location_system", "Stanton"),
        ("player_name", "Vega"),
        ("veh_name", "Anvil Arrow"),
        ("body_temp", "36,8 °C"),
        ("gravity", "1,0 g"),
        ("alt", "12 480 m"),
        ("heading", "284°"),
        ("master_mode", "SCM"),
        ("crew_role", "Pilote"),
        ("jurisdiction", "microTech"),
        ("crime_stat", "0"),
        ("uec", "42 750 aUEC"),
        ("gear", "Rentré"),
        ("ext_temp", "−54 °C"),
        ("qt_dest", "Bajini Point"),
        ("wpn_ready_count", "4"),
    ] {
        r.values.insert(id, (text.into(), None));
    }
    for (id, n) in [
        ("health", 96),
        ("oxygen", 99),
        ("hunger", 78),
        ("thirst", 64),
        ("shields", 87),
        ("hull", 100),
        ("h2_fuel", 73),
        ("qt_fuel", 56),
    ] {
        r.values
            .insert(id, (format!("{n} %"), Some(n as f32 / 100.)));
    }
    r.values.insert(
        "heart_rate",
        (format!("{:.0} BPM", 74. + 3. * (t * 0.7).sin()), None),
    );
    r.values.insert(
        "speed",
        (format!("{:.0} m/s", 215. + 5. * (t * 0.4).sin()), None),
    );
    r
}
