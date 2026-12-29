//! Authored object labels. Only a recovered FindId may select its story.
//! Extra slots in a new tuning reuse the family's plate and text, never an
//! invented discovery, second payment, or a hard-coded collection total.
use super::{Collection, Family, FindId, Museum};

pub(crate) const DETAIL_PLATES: [(Family, u16); 9] = [
    (Family::Fossil, 1),
    (Family::Fossil, 2),
    (Family::Fossil, 3),
    (Family::Dinosaur, 1),
    (Family::Treasure, 1),
    (Family::Treasure, 2),
    (Family::Treasure, 3),
    (Family::Wreck, 1),
    (Family::ResearchStation, 1),
];

pub struct Label {
    pub title: &'static str,
    pub story: &'static str,
    pub clue: &'static str,
    pub section: &'static str,
}

pub fn label(family: Family, found: Option<FindId>) -> Label {
    use Family::*;
    let (section, clue) = match family {
        Fossil => (
            "Erdgeschichte",
            "Am ersten Weg hinter der Lichtung und in feuchten Wäldern liegen flache, gerillte Steine.",
        ),
        Dinosaur => (
            "Erdgeschichte",
            "An trockenen Waldrändern zeichnen sich manchmal kleine, helle Bögen im Schnee ab.",
        ),
        GiantCreature => (
            "Naturkunde",
            "Ganz unten im Tal ragen winzige Wipfel aus einer Schneewehe. Der ganze Hügel scheint zu atmen.",
        ),
        Treasure => (
            "Dorfleben",
            "Die alten Postboten machten gleich hinter den ersten Dörfern Rast. Was ließen sie am Weg zurück?",
        ),
        Wreck => (
            "Luftpost",
            "Wer über einem steilen Hang segelt, sollte die Böen kennen. Schau oberhalb der alten Wege nach.",
        ),
        ResearchStation => (
            "Wetterkunde",
            "Hoch über dem Wald standen früher die Wetterwarten. Der Schnee trägt hier oft feine Kreise.",
        ),
        AlienTechnology => (
            "Sternkunde",
            "Am fernen Ende des Wegenetzes leuchtet der Schnee manchmal jadegrün. Das Licht hat keinen Schatten.",
        ),
    };
    let Some(id) = found.filter(|id| id.family == family) else {
        return Label {
            title: "Noch unter Eis",
            story: clue,
            clue,
            section,
        };
    };
    let (title, story) = match (family, id.slot) {
        (Fossil, 0) => (
            "Die Zeitschnecke",
            "Ein ganzer Sommer passt in jede Rille. In der kleinsten glitzert noch ein Korn vom Strand, der hier vor dem Wald lag.",
        ),
        (Fossil, 1) => (
            "Das Blättermeer",
            "Quer über die Schale läuft der Abdruck eines Farns. Er muss sich auf den warmen Stein gelegt haben wie auf eine Bank.",
        ),
        (Fossil, 2) => (
            "Sanduhr im Stein",
            "In der letzten Kammer raschelt Sand. Als wir den Stein umdrehten, lief er genau einen Atemzug lang.",
        ),
        (Fossil, _) => (
            "Der kleine Mond",
            "Zwei Löcher am Rand sind glatt gerieben. Jemand trug dieses Stück Meer einmal an einer Schnur um den Hals.",
        ),
        (Dinosaur, 0) => (
            "Der Zapfenknacker",
            "Unter dem Kiefer lag ein zerdrückter Zapfen. Er hat genau so viele Kerben wie das kleine Gebiss.",
        ),
        (Dinosaur, _) => (
            "Winterschläfer",
            "Die Schwanzspitze liegt dicht am Kopf. Zwischen den Rippen steckte ein Büschel weiches Moos.",
        ),
        (GiantCreature, _) => (
            "Der Wanderwald",
            "Die Bäume auf seinem Rücken neigen sich im selben Takt. Wenn er ausatmet, rieseln winzige Zapfen ins Moos.",
        ),
        (Treasure, 0) => (
            "Sonntagskiste",
            "Die versiegelte Rolle ist ein Rezept. Die letzte Zeile verrät das Geheimnis. „Für die Nachbarn gleich die doppelte Menge.“",
        ),
        (Treasure, 1) => (
            "Blaue Fäden",
            "Unter den Münzen lag ein einzelner Fäustling. An jedem Winterfest wurde eine Reihe in einer neuen Farbe gestrickt.",
        ),
        (Treasure, 2) => (
            "Hinterlegte Schlüssel",
            "Vier kleine Schlüssel und ein Schild aus Birkenrinde. „Für alle, die vor uns nach Hause kommen.“",
        ),
        (Treasure, _) => (
            "Regenkonzert",
            "Eine Handvoll Eicheln rollt im doppelten Boden hin und her. Geschlossen klingt die Kiste wie Regen auf dem Hüttendach.",
        ),
        (Wreck, 0) => (
            "Letzte Luftpost",
            "Die Landekufe ist verbogen, der Brief darin noch trocken. Auf dem Umschlag steht nur „An die erste offene Tür“.",
        ),
        (Wreck, _) => (
            "Der Wolkensammler",
            "Unter dem Sitz steckt ein Heft. Auf jeder Seite ist dieselbe Wolke, bis sie sich auf der letzten in Regen auflöst.",
        ),
        (ResearchStation, 0) => (
            "Frostfunk",
            "Der Empfänger knackt jeden Morgen dreimal. Früher haben die Kinder im Tal auf dieses Zeichen hin die Schulbrote eingepackt.",
        ),
        (ResearchStation, _) => (
            "Kuckucksuhr",
            "Der vierte Schalter stellt keine Frequenz ein. Er spielt den Ruf des letzten Kuckucks vor dem langen Winter.",
        ),
        (AlienTechnology, _) => (
            "Das Sternenei",
            "In der Dämmerung summt der Kern. Hält man eine Tasse daneben, zeichnet der Tee unsere sieben Sternbilder nach.",
        ),
    };
    Label {
        title,
        story,
        clue,
        section,
    }
}

pub fn rarity(total: usize, most: usize) -> &'static str {
    match total {
        0 => "Nicht vertreten",
        1 => "Einzelstück",
        n if n == most => "Verbreitet",
        _ => "Selten",
    }
}

pub fn caption(catalog: &Museum, book: &Collection, selected: Option<FindId>) -> String {
    if let Some(s) = selected
        .filter(|id| book.contains(*id))
        .and_then(|id| catalog.sites().iter().find(|s| s.id == id))
    {
        let place = if s.home_district {
            "Am Heimatweg".into()
        } else if s.home_distance_m < 1000. {
            format!("{:.0} m von daheim", s.home_distance_m)
        } else {
            format!("{:.1} km von daheim", s.home_distance_m * 0.001).replace('.', ",")
        };
        format!("{place}   ·   {:.0} m über Seespiegel", s.elevation_m)
    } else {
        "Spur im Wald   ·   Fundort noch unbekannt".into()
    }
}
