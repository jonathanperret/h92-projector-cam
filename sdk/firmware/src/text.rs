//! Every text that the screen shows, once for each language.
//!
//! For another language: add a column here and its code in `settings.rs`. The tests check that each text fits its place.
//! The letters that exist are in `tools/make_art.py`.

macro_rules! texts {
    ($($(#[$doc:meta])* $name:ident: $en:literal, $fr:literal;)*) => {
        pub struct Texts { $($(#[$doc])* pub $name: &'static str,)* }
        /// In the order of the setting's values
        static LANGUAGES: [Texts; 2] = [Texts { $($name: $en,)* }, Texts { $($name: $fr,)* }];
        impl Texts {
            /// All of them, for the tests.
            pub fn all(&self) -> impl Iterator<Item = &'static str> { [$(self.$name),*].into_iter() }
        }
    };
}

impl Texts {
    pub fn of(language: u8) -> &'static Texts {
        &LANGUAGES[language as usize % LANGUAGES.len()]
    }
}

texts! {
    /// The language's own name
    own_name: "English", "Français";
    // Home menu
    camera: "Camera", "Photo";
    video: "Video", "Vidéo";
    album: "Album", "Album";
    music: "Music", "Musique";
    apps: "Apps", "Applis";
    tools: "Tools", "Outils";
    settings: "Settings", "Réglages";
    computer: "Computer", "Ordinateur";
    // Settings
    volume: "Volume", "Volume";
    photo_size: "Photo size", "Taille des photos";
    video_size: "Video size", "Taille des vidéos";
    loop_recording: "Loop recording", "Film en boucle";
    screen_off: "Screen goes dark", "Écran éteint";
    auto_off: "Switches off", "Arrêt automatique";
    language: "Language", "Langue";
    defaults: "Start afresh", "Tout remettre à zéro";
    about: "About", "À propos";
    off: "Never", "Jamais";
    ask_defaults: "Put all settings back?", "Remettre les réglages ?";
    made_1: "Free software in Rust,", "Logiciel libre en Rust,";
    made_2: "made for this camera", "fait pour cet appareil";
    yes: "Yes", "Oui";
    no: "No", "Non";
    done: "Done", "C'est fait";
    not_saved: "Not saved: no card", "Pas enregistré : pas de carte";
    // Anywhere
    being_made: "Still being made", "Encore en travaux";
    eyes: "Do not look into the lamp", "Ne regarde pas la lampe";
    no_projector_on_charger: "Not while charging", "Pas pendant la charge";
    no_projector_here: "No projector here", "Pas de projecteur ici";
    charging: "Charging", "En charge";
    charge_me: "Please charge me", "Recharge-moi";
    bye: "Bye!", "À bientôt !";
}
