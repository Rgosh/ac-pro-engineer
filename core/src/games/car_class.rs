//! What kind of car this is, and the numbers that follow from it.
//!
//! A GT3 on carbon brakes runs its fronts at 520 °C and is fine; a road car at
//! 520 °C has boiled its fluid. A Formula car wants its tyres above 90 °C; the
//! same reading on a street tyre is the far side of its window. Until this
//! existed the engineer judged both against **one** band — 70–105 °C and a
//! single 800 °C brake ceiling — which is a band that is wrong for almost
//! every car and merely quiet for the rest. That is why the advice went so
//! silent: not because there was nothing to say, but because the thresholds
//! were nobody's.
//!
//! # Where the class comes from
//!
//! The car's own id, which both games publish and which is descriptive in
//! both: `lamborghini_huracan_gt3_evo`, `mercedes_amg_gt4`, `ks_ferrari_sf70h`,
//! `porsche_991ii_gt3_cup`. Assetto Corsa also ships `ui_car.json` with tags —
//! `gt3`, `#GT4`, `singleseater`, `vintage` — and those are used first where
//! they are there, because they are the game's own answer rather than a guess
//! about a string.
//!
//! **`Unknown` is a real answer**, and the important one: a mod car with a
//! name nobody has seen keeps the driver's own settings rather than being
//! forced into a class it may not belong to.
//!
//! # Where the numbers come from
//!
//! Published operating windows, not invention:
//!
//! * **GT3** — ACC's dry Pirellis work between 70 and 100 °C with peak grip at
//!   80–90 °C, and iRacing's GT3s are quoted the same 80–90 °C. The recording
//!   this project pins Competizione to shows cores of 85–98 °C over two laps at
//!   Spa, which sits exactly there.
//! * **Brakes, carbon** — GT3 practice is fronts at or under 600–650 °C and
//!   rears near 450 °C, with real carbon-ceramic discs plateauing at
//!   550–750 °C. The same recording shows 520 °C front against 257 °C rear,
//!   which is why the ceilings here are per axle: one number for all four
//!   corners is either too low for the fronts or blind to the rears.
//! * **Formula** — slicks in the 80–110 °C band, with the harder compounds
//!   higher still.
//! * **GT4 and touring** — around 80–90 °C, the same order as GT3 on softer
//!   rubber and less downforce.
//! * **Road and vintage** — the application's original 70–105 °C, which was
//!   chosen against Assetto Corsa's street cars and is right for them.
//!
//! * **Karts, stock cars and dirt** — recognised, and **no window at all**.
//!   Nothing published was found that a number could be taken from, and the
//!   nearest class's numbers are about another tyre. [`CarClass::window`] is
//!   `None` there and the advice built on it keeps quiet.
//!
//! A window belongs to the games it was checked against as well as to its
//! class: Le Mans Ultimate's GT3 is not on Competizione's Pirelli. That half is
//! [`Capabilities::windows_unproven`](super::Capabilities::windows_unproven).
//!
//! # The names each game uses
//!
//! Collected from other programs' public tables on 23 December 2026 and not
//! from the games, so **unconfirmed until a recording says them**:
//!
//! * **Le Mans Ultimate** — `Hyper`, `Hypercar`, `LMP2`, `LMP2_ELMS`, `LMP3`,
//!   `GTE`, `GT3` (TinyPedal's table of classes); the class is sold as LMGT3.
//! * **Automobilista 2** — `GT3_Gen2`, `P1Gen2`, `F-Ultimate_Gen2`, and about
//!   a hundred more (mauserrifle/simresults and SpeedHQ/RaceIQ, both copied
//!   from the dedicated server's own list).
//! * **iRacing** — the short name of a class, which for a class of one car is
//!   that car's name (SpeedHQ/RaceIQ's copy of iRacing's own data).
//! * **Assetto Corsa EVO** — publishes no class; the names are the published
//!   list of cars (coachdaveacademy.com/tutorials/assetto-corsa-evo-car-list).
//!
//! Sources of the windows are listed in `docs/plan-0.4.0-car-classes.md` beside the table, so
//! a number can be argued with rather than merely disbelieved.

/// The kind of car, as far as an engineer's numbers are concerned.
///
/// Deliberately coarse. The point is not to catalogue motorsport — it is that
/// four groups of cars want four different answers to "is this tyre hot", and
/// a finer split would be more classes than there is evidence to fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CarClass {
    /// Single-seaters: Formula 1, 2, 3, and anything else with wings and no
    /// roof. The hottest tyres and the strongest brakes.
    Formula,
    /// Le Mans prototypes and their like.
    Prototype,
    /// GTE, GT2 and the GT1-era cars: slicks and carbon, a shade harder worked
    /// than GT3.
    GrandTouringPro,
    /// GT3, the class most of this project's evidence comes from.
    Gt3,
    /// GT4, and one-make cup cars on the same kind of rubber.
    Gt4,
    /// Saloons and touring cars — TCR, the ACC challengers, the road-derived
    /// racers.
    TouringCar,
    /// Road cars, including the fast ones. Street or semi-slick tyres and
    /// steel brakes.
    Road,
    /// Anything old enough that its tyres and brakes are of another era.
    Vintage,
    /// Karts, with gearbox and without. No window.
    Kart,
    /// NASCAR's kind and Brazil's: heavy saloons built for ovals or shaped
    /// like it. No window.
    StockCar,
    /// Dirt ovals, rallycross, stadium trucks. No window.
    OffRoad,
    /// Not recognised — a mod, a name nobody has seen, or nothing loaded yet.
    ///
    /// The default, and it means "keep the driver's own settings". Guessing a
    /// class for an unknown car is how a mod ends up judged against numbers
    /// that were never about it.
    #[default]
    Unknown,
}

/// The operating windows one class expects, in the units the reading carries.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClassWindow {
    /// Tyre temperature, °C: below is cold, above is overheating. Whichever
    /// measurement the game publishes — the core or the tread mean — is
    /// judged against this, and the two are close enough on a working tyre
    /// that one band covers both. What is *not* close enough is a GT3 against
    /// a road car, which is what this type is for.
    pub tyre_c: (f32, f32),
    /// What the front brakes may reach, °C.
    pub brake_front_max_c: f32,
    /// ...and the rears, which run far cooler on anything with a forward
    /// brake bias. One ceiling for all four is either too low for the fronts
    /// or blind to the rears.
    pub brake_rear_max_c: f32,
    /// Hot tyre pressure to aim for, psi, where the class has a customary one.
    pub hot_pressure_psi: f32,
}

impl CarClass {
    /// What this class calls normal, or `None` where nobody has published
    /// numbers this program could stand behind.
    pub const fn window(self) -> Option<ClassWindow> {
        Some(match self {
            CarClass::Kart | CarClass::StockCar | CarClass::OffRoad => return None,
            // Slicks in the 80–110 band; carbon brakes that live above what a
            // GT3 would call cooked.
            CarClass::Formula => ClassWindow {
                tyre_c: (85.0, 110.0),
                brake_front_max_c: 900.0,
                brake_rear_max_c: 800.0,
                hot_pressure_psi: 21.0,
            },
            CarClass::Prototype => ClassWindow {
                tyre_c: (80.0, 105.0),
                brake_front_max_c: 750.0,
                brake_rear_max_c: 600.0,
                hot_pressure_psi: 24.0,
            },
            CarClass::GrandTouringPro => ClassWindow {
                tyre_c: (80.0, 100.0),
                brake_front_max_c: 700.0,
                brake_rear_max_c: 500.0,
                hot_pressure_psi: 27.0,
            },
            // The class with the most evidence behind it: 70–100 working,
            // 80–90 at peak, and the fronts at 600–650 before it matters.
            CarClass::Gt3 => ClassWindow {
                tyre_c: (75.0, 100.0),
                brake_front_max_c: 650.0,
                brake_rear_max_c: 500.0,
                hot_pressure_psi: 27.5,
            },
            CarClass::Gt4 => ClassWindow {
                tyre_c: (75.0, 95.0),
                brake_front_max_c: 600.0,
                brake_rear_max_c: 450.0,
                hot_pressure_psi: 27.0,
            },
            CarClass::TouringCar => ClassWindow {
                tyre_c: (70.0, 95.0),
                brake_front_max_c: 550.0,
                brake_rear_max_c: 450.0,
                hot_pressure_psi: 28.0,
            },
            // The application's original band, which was chosen against
            // Assetto Corsa's street cars and is right for them.
            CarClass::Road | CarClass::Unknown => ClassWindow {
                tyre_c: (70.0, 105.0),
                brake_front_max_c: 500.0,
                brake_rear_max_c: 400.0,
                hot_pressure_psi: 27.5,
            },
            // Crossplies and drums do not want to be hot, and there is no
            // sense in a modern ceiling on brakes that fade at half of it.
            CarClass::Vintage => ClassWindow {
                tyre_c: (60.0, 90.0),
                brake_front_max_c: 400.0,
                brake_rear_max_c: 350.0,
                hot_pressure_psi: 26.0,
            },
        })
    }

    /// How it is said on a screen.
    pub const fn label(self) -> &'static str {
        match self {
            CarClass::Formula => "Formula",
            CarClass::Prototype => "Prototype",
            CarClass::GrandTouringPro => "GTE / GT2",
            CarClass::Gt3 => "GT3",
            CarClass::Gt4 => "GT4",
            CarClass::TouringCar => "Touring",
            CarClass::Road => "Road",
            CarClass::Vintage => "Vintage",
            CarClass::Kart => "Kart",
            CarClass::StockCar => "Stock car",
            CarClass::OffRoad => "Off-road",
            CarClass::Unknown => "Unknown",
        }
    }

    /// The same, in the driver's language. Under keys of its own: a class
    /// called Road is not the word for what a car drives on.
    pub fn title(self, ru: bool) -> &'static str {
        if !ru {
            return self.label();
        }
        let key = match self {
            CarClass::Formula => "class: Formula",
            CarClass::Prototype => "class: Prototype",
            CarClass::TouringCar => "class: Touring",
            CarClass::Road => "class: Road",
            CarClass::Vintage => "class: Vintage",
            CarClass::Kart => "class: Kart",
            CarClass::StockCar => "class: Stock car",
            CarClass::OffRoad => "class: Off-road",
            CarClass::Unknown => "class: Unknown",
            _ => return self.label(),
        };
        crate::i18n::Translate::tr(key, true)
    }

    /// Whether this class was recognised at all.
    ///
    /// What it gates: an unknown car keeps the driver's own thresholds. It is
    /// the same distinction the capability flags draw — not knowing and
    /// knowing a default are different answers.
    pub const fn is_known(self) -> bool {
        !matches!(self, CarClass::Unknown)
    }

    /// Whether this car has a wing worth being told to adjust.
    ///
    /// **The reason this exists is a review.** A driver setting up a road car
    /// was told by the engineer to add front downforce, which is advice about
    /// a part the car does not have — and being told to change something that
    /// is not there is worse than being told nothing, because it is the line
    /// that makes somebody stop believing the other seven.
    ///
    /// `Unknown` is deliberately on the *true* side, unlike everywhere else in
    /// this type. A mod nobody has seen is far more often a race car than a
    /// road car, and the cost of the two mistakes is not symmetric: advice
    /// about a wing that is not there is a line to ignore, and silence about
    /// one that is there is a change nobody makes.
    pub const fn has_adjustable_aero(self) -> bool {
        !matches!(
            self,
            CarClass::Road | CarClass::Vintage | CarClass::Kart | CarClass::StockCar
        )
    }

    /// Work out the class from the car's id and, where a game supplies them,
    /// its own tags.
    ///
    /// Tags win: they are the game's answer rather than a guess about a
    /// string. Assetto Corsa ships them in `ui_car.json` (`gt3`, `#GT4`,
    /// `singleseater`, `vintage`); Competizione has none, and does not need
    /// them — every one of its car ids says what it is.
    ///
    /// **The games' class names as whole words first** — see [`in_words`] —
    /// because the ladder below looks for pieces of a word: `NASCAR Cup` is
    /// not a one-make cup and AMS2's `Hypercars` are road cars.
    pub fn identify(car_id: &str, tags: &[String]) -> Self {
        // A tag with a `#` is Assetto Corsa's, whose words mean other things.
        let named = tags.iter().filter(|tag| !tag.trim_start().starts_with('#'));
        if let Some(class) = named.clone().find_map(|tag| in_words(tag)) {
            return class;
        }
        // iRacing's old Cup car is in a class called just that.
        if named.clone().any(|tag| tag == "Cup") && in_words(car_id) == Some(CarClass::StockCar) {
            return CarClass::StockCar;
        }
        let tagged: Vec<String> = tags.iter().map(|tag| tag.to_lowercase()).collect();
        let has = |needle: &str| tagged.iter().any(|tag| tag.contains(needle));

        // Order matters throughout: `gt3` is a substring of nothing here, but
        // `gt4` and `gt3` both contain `gt`, and a cup car's id contains its
        // base class as well.
        if has("singleseater") || has("formula") || has("open wheel") {
            return CarClass::Formula;
        }
        // **Cup cars before the tags that call them GT3.** Kunos tags the
        // 911 GT3 Cup `#GT3` — reasonably, it is a GT3-badged Porsche — and
        // this ladder returning on that tag meant the id never got looked at,
        // so `from_id`'s deliberate cup rule below was unreachable on the game
        // that has tags at all. A Cup car judged against GT3 windows is judged
        // on half the downforce and softer rubber than the numbers were taken
        // from.
        // A Cupra is not a cup car.
        let cup = tagged
            .iter()
            .any(|tag| tag.replace("cupra", "").contains("cup"));
        if cup || Self::is_one_make(car_id) {
            return CarClass::Gt4;
        }
        // `Hypercar` is how rFactor 2 and Le Mans Ultimate name the top class.
        if has("prototype") || has("lmp") || has("hypercar") {
            return CarClass::Prototype;
        }
        if has("gt4") {
            return CarClass::Gt4;
        }
        if has("gte") || has("gt2") || has("gt1") {
            return CarClass::GrandTouringPro;
        }
        if has("gt3") {
            return CarClass::Gt3;
        }
        if has("vintage") {
            return CarClass::Vintage;
        }
        if has("touring") || has("tcr") {
            return CarClass::TouringCar;
        }

        Self::from_id(car_id)
    }

    /// A one-make racer: a Cup car, or an Audi TT/RS one-make challenger.
    ///
    /// Its own function because **both** classifiers need it and only one of
    /// them had it. Their ids carry the base class as well as the series, and
    /// so do the game's tags.
    fn is_one_make(car_id: &str) -> bool {
        let id = car_id.to_lowercase();
        id.contains("_cup") || id.contains("cup_") || (id.contains("_st") && id.contains("audi"))
    }

    /// The class a car's id alone gives away.
    ///
    /// Both games name their cars descriptively, and Competizione's are
    /// exhaustively so — `lamborghini_huracan_gt3_evo2`,
    /// `mercedes_amg_gt4`, `porsche_992_gt3_cup`, `bmw_m2_cs_racing`. This is
    /// the whole classifier for that game and the fallback for the other.
    ///
    /// A name with a space in it is one a game shows its driver — iRacing's
    /// `Dallara P217` — and is read by its words before this looks for pieces.
    /// Assetto Corsa's and Competizione's ids have none and go straight on.
    pub fn from_id(car_id: &str) -> Self {
        if car_id.contains(' ')
            && let Some(class) = in_words(car_id)
        {
            return class;
        }
        let id = car_id.to_lowercase();

        // Cup and one-make racers first: their ids carry the base class too,
        // so `porsche_992_gt3_cup` would otherwise read as a GT3 — which it
        // is not, on softer rubber and half the downforce.
        if Self::is_one_make(car_id) {
            return CarClass::Gt4;
        }
        if id.contains("gt4") {
            return CarClass::Gt4;
        }
        if id.contains("gte") || id.contains("gt2") || id.contains("_gt1") {
            return CarClass::GrandTouringPro;
        }
        if id.contains("gt3") {
            return CarClass::Gt3;
        }
        // Assetto Corsa's single-seaters, which have no common word in their
        // names: `ks_ferrari_sf70h`, `ks_ferrari_sf15t`, `lotus_exos_125`,
        // `ks_lotus_98t`, `dallara_f312`, `tatuusfa1`.
        if id.contains("formula")
            || id.contains("_sf7")
            || id.contains("_sf1")
            || id.contains("exos")
            || id.contains("dallara")
            || id.contains("tatuus")
            || id.contains("f2004")
            || id.contains("98t")
        {
            return CarClass::Formula;
        }
        if id.contains("lmp") || id.contains("_p1") || id.contains("prototype") {
            return CarClass::Prototype;
        }
        // Competizione's touring challengers, and the TCR-shaped things in
        // Assetto Corsa.
        if id.contains("cs_racing") || id.contains("tcr") || id.contains("_st_") {
            return CarClass::TouringCar;
        }

        CarClass::Unknown
    }
}

/// The words of a name: lower case, split at everything that is not a letter
/// or a digit. `F-Ultimate_Gen2` is `f`, `ultimate`, `gen2`.
fn words_of(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// The class a name states in whole words, and `None` where it states none —
/// which includes every word Assetto Corsa's own files use for a class
/// (`street`, `race`), so its cars are still decided where they always were.
///
/// Names only, never a guess from a maker: a name this does not know is left
/// to the older rules, and to `Unknown` after them.
fn in_words(name: &str) -> Option<CarClass> {
    use CarClass::*;

    let words = words_of(name);
    let has = |word: &str| words.iter().any(|w| w == word);
    let starts = |prefix: &str| words.first().is_some_and(|w| w.starts_with(prefix));
    // The words in a row, anywhere in the name.
    let says = |phrase: &str| {
        let phrase: Vec<&str> = phrase.split(' ').collect();
        words.windows(phrase.len()).any(|run| run == phrase)
    };
    let any = |phrases: &[&str]| phrases.iter().any(|phrase| says(phrase));

    // A whole name that means one thing in one game.
    let whole = match words.join(" ").as_str() {
        // Le Mans Ultimate, and the prototypes of AMS2 and iRacing.
        "hyper" | "hypercar" | "lmp1" | "lmp2" | "lmp2 elms" | "lmp3" | "lmdh" | "lmh" | "gtp"
        | "dpi" | "p1" | "p1gen2" | "p2" | "p3" | "p4" | "group c" => Some(Prototype),
        // AMS2's plural is the Valkyrie and the Revuelto, on the road.
        "hypercars" | "supercars" => Some(Road),
        "gt1" | "gt1 05" | "gt2 05" | "gtr 04" | "gte" => Some(GrandTouringPro),
        "lmgt3" | "gt3 gen2" | "gt3n" | "gtd class" => Some(Gt3),
        "gt4n" => Some(Gt4),
        // One make each, and a road car's shape under all of them.
        "tsicup" | "lancercup" | "minichallenge" | "copauno" | "copafusca" | "montana"
        | "group a" | "touring car" | "roartouringcar" => Some(TouringCar),
        "gtcupn" | "g40cup" | "g55supercup" | "super trofeo" => Some(Gt4),
        "tc60s" | "tc60s2" | "tc70s" | "lotus 49" => Some(Vintage),
        "oldstock" | "truck" | "srx" => Some(StockCar),
        "rx" | "stt" | "kartcross" | "kart cross" | "f dirt" => Some(OffRoad),
        "f5" | "fe g1" | "sbrs" => Some(Formula),
        _ => None,
    };
    if whole.is_some() {
        return whole;
    }

    // Dirt before the ovals: `Dirt Street Stock` is a stock car on neither.
    if starts("dirt")
        || ["dlm", "dsc", "dms", "rallycross", "wrc", "grc"]
            .iter()
            .any(|w| has(w))
        || any(&["cross car", "pro 2", "pro 4", "usac sprint", "sprint car"])
    {
        return Some(OffRoad);
    }
    // iRacing's `NASCAR Cup` is not a one-make cup, and AMS2's American stock
    // cars are `Stock_USA_Gen3`.
    if has("nascar")
        || has("arca")
        || starts("stockcar")
        || any(&[
            "stock usa",
            "stock car",
            "stock cars",
            "street stock",
            "street stocks",
            "mini stock",
            "late model",
            "whelen modified",
            "sk modified",
        ])
    {
        return Some(StockCar);
    }
    if starts("kart") || has("superkart") {
        return Some(Kart);
    }
    // AMS2's formulas are an `F-` and a kind: the ones of the sixties are on
    // the tyres of the sixties.
    if words.first().is_some_and(|w| w == "f")
        && let Some(kind) = words.get(1)
    {
        match kind.as_str() {
            "vintage" => return Some(Vintage),
            "ultimate" | "classic" | "retro" | "hitech" | "reiza" | "usa" | "v8" | "v10"
            | "v12" | "inter" | "junior" | "trainer" | "vee" | "3" => return Some(Formula),
            _ => {}
        }
    }
    // `Cup` before the class it is built from, as the older ladder has it —
    // which knows an id's `gt3_cup` and not a name's `GT3 Cup`.
    if any(&["gt3 cup", "carrera cup", "911 cup"]) {
        return Some(Gt4);
    }
    if has("tcr")
        || has("v8supercars")
        || has("superv8")
        || any(&["supercars gen", "supercars 2019", "v8 supercar"])
    {
        return Some(TouringCar);
    }
    // The road cars a racing class is named after. The Clubsport is the one
    // of them that races.
    if any(&["gt3 rs", "gt3 touring", "gt4 rs", "gt2 rs"]) && !has("clubsport") {
        return Some(Road);
    }
    // A 996 GT3 RSR raced in GT2.
    if any(&["gt3 rsr", "911 rsr"]) {
        return Some(GrandTouringPro);
    }
    // iRacing's cars that name no class, and would otherwise be read by their
    // maker: Dallara builds both kinds.
    if has("gtp")
        || has("lmp1")
        || any(&[
            "daytona prototype",
            "dallara p217",
            "ligier js p320",
            "arx 01c",
            "arx 06",
            "bmw m hybrid",
            "ferrari 499p",
            "porsche 919",
            "audi r18",
            // Le Mans Ultimate's, which are named as the makers name them.
            "cadillac v series",
            "porsche 963",
            "toyota gr010",
            "peugeot 9x8",
            "vanwall 680",
            "glickenhaus scg007",
            "oreca 07",
            "lamborghini sc63",
            "alpine a424",
            "isotta fraschini",
        ])
    {
        return Some(Prototype);
    }
    if any(&[
        "ferrari sf 25",
        "mclaren mp4 30",
        "williams fw31",
        "williams toyota fw31",
        "lotus 79",
        "indy pro 2000",
        "pro mazda",
        "usf 2000",
        "fia f4",
        "ray ff1600",
        "w12 e",
        "w13 e",
        "mercedes amg w13",
        "sf lights",
        "super sf23",
        "super sf23h",
        "super sf23t",
        "renault 2 0",
        "renault 3 5",
        "pro 2000",
    ]) || ["fvee", "dw12"].iter().any(|w| has(w))
    {
        return Some(Formula);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the game itself names them, on a page of 36 cars at Monza.
    #[test]
    fn le_mans_ultimates_cars_are_known_by_their_names() {
        for (name, expected) in [
            ("Cadillac V-Series.R", CarClass::Prototype),
            ("Porsche 963", CarClass::Prototype),
            ("Toyota GR010", CarClass::Prototype),
            ("Ferrari 499P", CarClass::Prototype),
            ("Peugeot 9x8", CarClass::Prototype),
            ("Vanwall 680", CarClass::Prototype),
            ("Glickenhaus SCG007", CarClass::Prototype),
            ("Oreca 07", CarClass::Prototype),
            ("Ferrari 488 GTE EVO", CarClass::GrandTouringPro),
            ("Corvette C8.R GTE", CarClass::GrandTouringPro),
            ("Porsche 911 RSR-19", CarClass::GrandTouringPro),
        ] {
            assert_eq!(CarClass::from_id(name), expected, "{name}");
        }
    }

    /// Competizione's ids classify themselves, which is the whole reason that
    /// game needs no car catalogue on disk.
    #[test]
    fn competiziones_own_names_say_what_they_are() {
        for (id, expected) in [
            ("lamborghini_huracan_gt3_evo", CarClass::Gt3),
            ("ferrari_296_gt3", CarClass::Gt3),
            ("porsche_991ii_gt3_r", CarClass::Gt3),
            ("mercedes_amg_gt4", CarClass::Gt4),
            ("alpine_a110_gt4", CarClass::Gt4),
            ("porsche_991ii_gt3_cup", CarClass::Gt4),
            ("bmw_m2_cs_racing", CarClass::TouringCar),
            ("ferrari_296_gt2", CarClass::GrandTouringPro),
        ] {
            assert_eq!(CarClass::from_id(id), expected, "{id}");
        }
    }

    /// Assetto Corsa's, including the single-seaters, whose names share no
    /// common word at all.
    #[test]
    fn assetto_corsas_names_mostly_do_too() {
        for (id, expected) in [
            ("ks_ferrari_488_gt3", CarClass::Gt3),
            ("bmw_z4_gt3", CarClass::Gt3),
            ("ks_ferrari_sf70h", CarClass::Formula),
            ("ks_ferrari_sf15t", CarClass::Formula),
            ("lotus_exos_125", CarClass::Formula),
            ("tatuusfa1", CarClass::Formula),
            ("ks_audi_r18_etron_quattro", CarClass::Unknown),
            ("abarth500", CarClass::Unknown),
        ] {
            assert_eq!(CarClass::from_id(id), expected, "{id}");
        }
    }

    /// **A Cup car is not a GT3, whichever way it is asked.**
    ///
    /// Kunos tags the 911 GT3 Cup `#GT3`, reasonably enough — it is a
    /// GT3-badged Porsche. The tag ladder returned on that and the id was
    /// never looked at, so the cup rule written into `from_id` was unreachable
    /// on the only game that has tags. The two classifiers gave the same car
    /// two different classes, and the one that won judged it against GT3
    /// windows: another class's rubber and another class's downforce.
    #[test]
    fn a_cup_car_is_not_a_gt3_however_it_is_asked() {
        let tags = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        for (id, tag_list) in [
            ("porsche_991ii_gt3_cup", tags(&["gt3"])),
            ("ks_porsche_911_gt3_cup_2017", tags(&["#GT3", "#Cup"])),
            ("porsche_992_gt3_cup", tags(&[])),
        ] {
            assert_eq!(
                CarClass::identify(id, &tag_list),
                CarClass::Gt4,
                "{id} with {tag_list:?}"
            );
            assert_eq!(
                CarClass::identify(id, &tag_list),
                CarClass::from_id(id),
                "the two classifiers disagree about {id}"
            );
        }

        // And the rule is narrow: a GT3 that is not a cup car is still a GT3.
        assert_eq!(
            CarClass::identify("porsche_991ii_gt3_r", &tags(&["gt3"])),
            CarClass::Gt3
        );
    }

    /// A game's own tags beat a guess about a string, and Assetto Corsa has
    /// them.
    #[test]
    fn the_games_own_tags_win() {
        let tags = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        assert_eq!(
            CarClass::identify("abarth500", &tags(&["street", "hot hatchback"])),
            CarClass::Unknown,
            "a road car with no class tag stays unknown rather than being guessed"
        );
        assert_eq!(
            CarClass::identify("ks_mazda_787b", &tags(&["#Vintage GT", "race"])),
            CarClass::Vintage
        );
        assert_eq!(
            CarClass::identify("some_mod_car", &tags(&["singleseater", "gp"])),
            CarClass::Formula,
            "a mod that carries the game's tags is classified by them"
        );
        assert_eq!(
            CarClass::identify("some_mod_car", &[]),
            CarClass::Unknown,
            "and one that carries nothing is not"
        );
    }

    /// The windows have to be windows: a minimum below a maximum, and the
    /// fronts allowed to run hotter than the rears on every class.
    #[test]
    fn every_window_is_the_right_way_round() {
        for class in [
            CarClass::Formula,
            CarClass::Prototype,
            CarClass::GrandTouringPro,
            CarClass::Gt3,
            CarClass::Gt4,
            CarClass::TouringCar,
            CarClass::Road,
            CarClass::Vintage,
            CarClass::Unknown,
        ] {
            let window = class.window().expect("this class has numbers");
            assert!(
                window.tyre_c.0 < window.tyre_c.1,
                "{}: {:?}",
                class.label(),
                window.tyre_c
            );
            assert!(
                window.brake_front_max_c >= window.brake_rear_max_c,
                "{}: fronts do the work",
                class.label()
            );
            assert!(
                (15.0..=45.0).contains(&window.hot_pressure_psi),
                "{}: {} psi is not a tyre pressure",
                class.label(),
                window.hot_pressure_psi
            );
        }
    }

    /// The one that matters for Competizione: the recording this project pins
    /// that game to has to sit inside the class it belongs to.
    ///
    /// 85–98 °C cores and 520 °C fronts against 257 °C rears, from a Huracán
    /// GT3 EVO at Spa. A window that called any of that an alarm would be a
    /// window that cries wolf for a whole stint.
    #[test]
    fn the_recorded_gt3_session_sits_inside_the_gt3_window() {
        let window = CarClass::Gt3.window().expect("GT3 has numbers");
        for core in [85.3, 87.1, 87.9, 92.5, 98.0] {
            assert!(
                core > window.tyre_c.0 && core < window.tyre_c.1,
                "{core} °C is normal running for a GT3 and must not be an alert"
            );
        }
        assert!(519.7 < window.brake_front_max_c, "the fronts peaked at 520");
        assert!(257.2 < window.brake_rear_max_c, "and the rears at 257");
    }

    /// Which cars have a wing to be told about.
    ///
    /// The list is short enough to be written out, and writing it out is the
    /// point: adding a class tomorrow without deciding this leaves it on the
    /// `true` side by default, and that is the safe side only if somebody
    /// chose it.
    #[test]
    fn only_the_cars_with_a_wing_are_told_about_one() {
        for class in [
            CarClass::Formula,
            CarClass::Prototype,
            CarClass::GrandTouringPro,
            CarClass::Gt3,
            CarClass::Gt4,
            CarClass::TouringCar,
            // Rallycross has none and a dirt sprint car is mostly wing.
            CarClass::OffRoad,
            // A mod nobody recognised is far more often a race car than a
            // road one, and silence about a wing that is there costs more
            // than a line to ignore about one that is not.
            CarClass::Unknown,
        ] {
            assert!(
                class.has_adjustable_aero(),
                "{} has a wing worth advising about",
                class.label()
            );
        }
        for class in [
            CarClass::Road,
            CarClass::Vintage,
            CarClass::Kart,
            CarClass::StockCar,
        ] {
            assert!(
                !class.has_adjustable_aero(),
                "{} has no wing, and advice about one is what the review \
                 reported",
                class.label()
            );
        }
    }

    fn classed(class: &str, car: &str) -> CarClass {
        CarClass::identify(car, &[class.to_string()])
    }

    /// Every car that was in a test or a table before the four new games'
    /// names came, with the class it had then.
    #[test]
    fn no_car_that_had_a_class_has_another() {
        use CarClass::*;
        for (id, tag, expected) in [
            ("abarth500", "street", Unknown),
            ("abarth500_s1", "street", Unknown),
            ("alpine_a110_gt4", "", Gt4),
            ("bmw_m2_cs_racing", "", TouringCar),
            ("bmw_m3_gt2", "race", GrandTouringPro),
            ("bmw_z4_gt3", "race", Gt3),
            ("ferrari_296_gt2", "", GrandTouringPro),
            ("ferrari_296_gt3", "", Gt3),
            ("ferrari_458", "street", Unknown),
            ("ferrari_458_gt2", "race", GrandTouringPro),
            ("ferrari_488_gt3_evo", "", Gt3),
            ("ferrari_488_challenge_evo", "", Unknown),
            ("ferrari_laferrari", "street", Unknown),
            ("ks_audi_r18_etron_quattro", "race", Unknown),
            ("ks_ferrari_488_gt3", "race", Gt3),
            ("ks_ferrari_sf15t", "race", Formula),
            ("ks_ferrari_sf70h", "race", Formula),
            ("ks_mazda_787b", "race", Unknown),
            ("ks_mazda_mx5_cup", "race", Gt4),
            ("ks_mclaren_p1", "street", Prototype),
            ("ks_porsche_911_gt3_cup_2017", "race", Gt4),
            ("ks_porsche_911_gt3_r", "race", Gt3),
            ("ks_porsche_911_gt3_rs", "street", Gt3),
            ("lamborghini_huracan_gt3_evo", "", Gt3),
            ("lamborghini_huracan_st_evo2", "", TouringCar),
            ("lotus_2_eleven_gt4", "race", Gt4),
            ("lotus_98t", "race", Formula),
            ("lotus_evora_gte", "race", GrandTouringPro),
            ("lotus_evora_gte_carbon", "street", GrandTouringPro),
            ("lotus_exige_v6_cup", "street", Gt4),
            ("lotus_exos_125", "race", Formula),
            ("lotus_exos_125_s1", "race", Formula),
            ("mclaren_mp412c_gt3", "race", Gt3),
            ("mercedes_amg_gt3_evo", "", Gt3),
            ("mercedes_amg_gt4", "", Gt4),
            ("mercedes_sls_gt3", "race", Gt3),
            ("porsche_991ii_gt3_cup", "", Gt4),
            ("porsche_991ii_gt3_r", "", Gt3),
            ("porsche_992_gt3_cup", "", Gt4),
            ("rss_formula_hybrid_2021", "race", Formula),
            ("tatuusfa1", "race", Formula),
            ("vrc_lmp", "race", Prototype),
            // rFactor 2's, by the class its cars publish.
            ("Callaway C7", "GT3", Gt3),
            ("Toyota GR010", "Hypercar", Prototype),
            ("Corvette C6 #4", "Corvette C6 Pace Car", Unknown),
            ("Corvette C6 #4", "", Unknown),
        ] {
            assert_eq!(classed(tag, id), expected, "{id} in {tag:?}");
        }
        // Assetto Corsa's own tags, which mean what they meant.
        assert_eq!(classed("#Supercars", "ferrari_458"), Unknown);
        assert_eq!(classed("#Hypercars", "ferrari_laferrari"), Prototype);
        assert_eq!(classed("#Vintage GT", "ks_mazda_787b"), Vintage);
    }

    /// The class each new game names, whatever the car is called.
    #[test]
    fn the_new_games_classes_are_known() {
        use CarClass::*;
        for (class, expected) in [
            // Le Mans Ultimate.
            ("Hyper", Prototype),
            ("Hypercar", Prototype),
            ("LMP2", Prototype),
            ("LMP2_ELMS", Prototype),
            ("LMP3", Prototype),
            ("LMGT3", Gt3),
            ("GT3", Gt3),
            ("GTE", GrandTouringPro),
            // Automobilista 2.
            ("GT3_Gen2", Gt3),
            ("GT4", Gt4),
            ("GTE_LD", GrandTouringPro),
            ("GT1_05", GrandTouringPro),
            ("GT2_05", GrandTouringPro),
            ("P1Gen2", Prototype),
            ("P4", Prototype),
            ("LMDh", Prototype),
            ("LMP1_05", Prototype),
            ("DPI", Prototype),
            ("Group C", Prototype),
            ("F-Ultimate_Gen2", Formula),
            ("F-USA_Gen1", Formula),
            ("F-3", Formula),
            ("F-Vintage_Gen1", Vintage),
            ("F-Dirt", OffRoad),
            ("RX", OffRoad),
            ("Kartcross", OffRoad),
            ("KartGX390", Kart),
            ("SuperKart", Kart),
            ("StockCarV8_2024", StockCar),
            ("Stock_USA_Gen3", StockCar),
            ("SuperV8", TouringCar),
            ("TSICup", TouringCar),
            ("Carrera Cup", Gt4),
            ("Hypercars", Road),
            ("Supercars", Road),
            // Named, and not a class this program has: a Puma and a P4 of
            // the Ligier cup are nobody's GT3.
            ("GT5", Unknown),
            ("LES_2025", Unknown),
            ("Street", Unknown),
            // iRacing.
            ("GT3 Class", Gt3),
            ("GT3 2025", Gt3),
            ("NECGT323", Gt3),
            ("NECGT424", Gt4),
            ("GTE Class 2", GrandTouringPro),
            ("GTP", Prototype),
            ("NASCAR Cup", StockCar),
            ("NASCAR Trucks", StockCar),
            ("Street Stocks", StockCar),
            ("Dirt StreetStock", OffRoad),
            ("Supercars Gen 3", TouringCar),
            ("NEC PCup 2026", Gt4),
            ("Super SF23", Formula),
        ] {
            assert_eq!(classed(class, "Some Car"), expected, "{class}");
        }
    }

    /// Where the class says nothing, the name a driver is shown does.
    #[test]
    fn a_name_is_read_second() {
        use CarClass::*;
        for (car, expected) in [
            ("Dallara P217", Prototype),
            ("Dallara F3", Formula),
            ("Cadillac V-Series.R GTP", Prototype),
            ("Ferrari 499P", Prototype),
            ("Porsche 911 GT3 R (992)", Gt3),
            ("Porsche 911 GT3 Cup (992)", Gt4),
            ("Porsche 718 Cayman GT4 Clubsport", Gt4),
            ("Audi R8 LMS GT2", GrandTouringPro),
            ("Porsche 911 GT2 RS Clubsport Evo (991II)", GrandTouringPro),
            ("NASCAR Cup Series Next Gen Ford Mustang", StockCar),
            ("Dirt Sprint Car - 410", OffRoad),
            ("Audi RS3 LMS Gen2 TCR", TouringCar),
            ("Ferrari SF-25", Formula),
        ] {
            assert_eq!(classed("", car), expected, "{car}");
        }
        assert_eq!(
            classed("GT3 Class", "Dallara P217"),
            Gt3,
            "the class is asked first"
        );
        assert_eq!(
            classed("Cup", "NASCAR Cup Chevrolet Impala COT"),
            StockCar,
            "a series called Cup is not a one-make cup"
        );
    }

    /// Letters that look like a class inside something else.
    #[test]
    fn a_piece_of_a_word_is_not_a_class() {
        use CarClass::*;
        // On the road, named after the class they were built to enter.
        for car in [
            "Porsche 911 GT3 RS (992)",
            "Porsche 911 GT3 Touring",
            "Porsche 718 Cayman GT4 RS",
            "Porsche 911 GT2 RS",
        ] {
            assert_eq!(classed("", car), Road, "{car}");
        }
        // Raced in GT2 under a GT3's name.
        assert_eq!(classed("", "Porsche 996 GT3 RSR"), GrandTouringPro);
        // A year is not a class, whichever digits it ends in.
        assert_eq!(classed("GT3 2024", "GT4 lookalike"), Gt3);
        assert_eq!(classed("LMP2 2023", ""), Prototype);
        assert_eq!(classed("Season 2 2023", "Some Car"), Unknown);
        // The digit decides nothing on its own, and one is not the other.
        assert_eq!(in_words("LMP2"), Some(Prototype));
        assert_eq!(in_words("LMP3"), Some(Prototype));
        assert_eq!(in_words("LMP22"), None);
        assert_eq!(in_words("XLMP2X"), None);
        // `Pro 2` is a truck and `Pro 2000` is not.
        assert_eq!(classed("", "Lucas Oil Off Road Pro 2 Truck"), OffRoad);
        assert_eq!(classed("", "Indy Pro 2000 PM-18"), Formula);
        // A Cupra is not a cup car.
        assert_eq!(classed("Cupra TCR", "Leon"), TouringCar);
        assert_eq!(classed("Cupra", "Leon"), Unknown);
        for nothing in ["", " ", "---", "\u{0}", "#"] {
            assert_eq!(classed(nothing, nothing), Unknown, "{nothing:?}");
        }
    }

    #[test]
    fn a_class_without_published_numbers_has_none() {
        for class in [CarClass::Kart, CarClass::StockCar, CarClass::OffRoad] {
            assert!(class.is_known() && class.window().is_none(), "{class:?}");
        }
    }
}
