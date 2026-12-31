//! Every text that the screen shows, once for each language.
//!
//! For another language: add a column here and its code in `settings.rs`. The tests check that the texts fit.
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

/// Months, and days of the week from Monday, for each language
static MONTHS: [[&str; 12]; 2] = [
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ],
];
static DAYS: [[&str; 7]; 2] = [
    ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
    ["lu", "ma", "me", "je", "ve", "sa", "di"],
];
/// `month`: 1 to 12
pub fn month_name(language: u8, month: u8) -> &'static str {
    MONTHS[language as usize % MONTHS.len()][(month as usize + 11) % 12]
}
pub fn day_names(language: u8) -> &'static [&'static str; 7] {
    &DAYS[language as usize % DAYS.len()]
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
    // Tools
    calculator: "Calculator", "Calculatrice";
    stop_watch: "Stop watch", "Chronomètre";
    count_down: "Count down", "Minuteur";
    alarm: "Alarm clock", "Réveil";
    alarm_on: "On", "Marche";
    alarm_off: "Off", "Arrêt";
    turn_on: "Switch on", "Activer";
    turn_off: "Switch off", "Désactiver";
    change: "Change", "Changer";
    no_day: "Choose a day first", "Choisis d'abord un jour";
    any_key: "Any button stops it", "Un bouton l'arrête";
    calendar: "Calendar", "Calendrier";
    no_date: "Set the date first", "Règle d'abord la date";
    start: "Start", "Départ";
    stop: "Stop", "Stop";
    go_on: "Go on", "Continuer";
    zero: "Zero", "Zéro";
    time_is_up: "Time is up!", "C'est l'heure !";
    no_result: "No result", "Pas de résultat";
    // Settings
    volume: "Volume", "Volume";
    photo_size: "Photo size", "Taille photo";
    video_size: "Video size", "Taille vidéo";
    loop_recording: "Loop recording", "Film en boucle";
    screen_off: "Screen goes dark", "Écran éteint";
    auto_off: "Switches off", "S'éteint après";
    language: "Language", "Langue";
    date: "Date and time", "Date et heure";
    set: "Set", "Régler";
    no_such_date: "There is no such day", "Ce jour n'existe pas";
    clock_fails: "The clock does not work", "L'horloge ne marche pas";
    update: "Update", "Mise à jour";
    ask_update: "Install version", "Installer la version";
    /// What follows the version
    question_mark: "?", " ?";
    old_stays: "This version stays too", "Cette version reste aussi";
    no_update: "No update on the card", "Pas de mise à jour";
    update_foreign: "Not made for this camera", "Pas pour cet appareil";
    update_damaged: "The update is damaged", "Mise à jour abîmée";
    not_here: "Only after a normal start", "Après un départ normal";
    too_empty: "Charge me first", "Recharge-moi d'abord";
    stay_on: "Do not switch me off", "Ne m'éteins pas";
    update_fails: "The update failed", "Mise à jour échouée";
    update_done: "Switch me off and on now", "Éteins-moi et rallume-moi";
    defaults: "Reset settings", "Réinitialiser";
    about: "About", "À propos";
    off: "Never", "Jamais";
    ask_defaults: "Put all settings back?", "Remettre tous les réglages ?";
    format: "Format the card", "Formater la carte";
    ask_format: "Erase the whole card?", "Effacer toute la carte ?";
    all_lost: "Everything on it will be lost", "Tout son contenu sera perdu";
    leave_card: "Leave the card in", "Laisse la carte en place";
    format_fails: "The card cannot be formatted", "Formatage impossible";
    made_1: "Free software in Rust,", "Logiciel libre en Rust,";
    made_2: "made for this camera", "fait pour cet appareil";
    yes: "Yes", "Oui";
    no: "No", "Non";
    done: "Done", "C'est fait";
    not_saved: "Kept until I go off", "Gardé jusqu'à l'arrêt";
    // Camera
    grey: "Grey", "Gris";
    sepia: "Sepia", "Sépia";
    negative: "Negative", "Négatif";
    strong: "Vivid", "Vif";
    warm: "Warm", "Chaud";
    cold: "Cold", "Froid";
    card_full: "The card is full", "La carte est pleine";
    photo_fails: "No photo was taken", "La photo a échoué";
    video_fails: "The video broke off", "La vidéo s'est coupée";
    video_lost: "Video not saved", "Vidéo non enregistrée";
    lens_fails: "The camera does not work", "L'appareil ne marche pas";
    // Album
    photos: "Photos", "Photos";
    videos: "Videos", "Vidéos";
    favourites: "Favourites", "Favoris";
    no_photos: "No photos on the card", "Pas de photos sur la carte";
    no_videos: "No videos on the card", "Pas de vidéos sur la carte";
    no_favourites: "No photo has a star yet", "Aucune photo n'a d'étoile";
    ask_photo: "Delete this photo?", "Effacer cette photo ?";
    ask_video: "Delete this video?", "Effacer cette vidéo ?";
    unreadable: "Cannot be shown", "Illisible";
    not_played: "Cannot be played", "Lecture impossible";
    no_star: "Only for photos taken here", "Pour les photos d'ici";
    not_changed: "The card was not changed", "La carte n'a pas changé";
    // Music
    no_music: "No music in the folder MP3", "Rien dans le dossier MP3";
    // Apps
    no_card: "No memory card", "Pas de carte mémoire";
    no_apps: "No apps on the card", "Pas d'applis sur la carte";
    card_fails: "Cannot read the card", "Carte illisible";
    app_fails: "This app does not start", "L'appli ne démarre pas";
    one_moment: "One moment", "Un instant";
    // Computer
    plug_in: "Plug me into a computer", "Branche-moi à un ordinateur";
    eject: "Eject the disk, then press a key", "Éjecte, puis une touche";
    off_and_on: "Switch me off and on first", "Éteins-moi et rallume-moi";
    // Anywhere
    repair: "Repair over USB", "Réparation par USB";
    reset_hole: "Reset switches me off", "Reset m'éteint";
    eyes: "Do not look into the lamp", "Ne regarde pas la lampe";
    no_projector_here: "No projector here", "Pas de projecteur ici";
    charge_me: "Please charge me", "Recharge-moi";
    bye: "Bye!", "À bientôt !";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::{BIG, TEXT};
    use crate::draw::W;
    #[test]
    fn every_letter_exists_and_every_text_fits() {
        for t in &LANGUAGES {
            for text in t.all() {
                assert!(text.chars().all(|c| TEXT.has(c) && BIG.has(c)), "{text}");
                // The band at the bottom has 16 pixels beside its words
                assert!(TEXT.width(text) <= W - 32, "{text}");
            }
            let large = [
                t.camera, t.video, t.album, t.music, t.apps, t.tools, t.settings, t.computer,
            ];
            for text in large.into_iter().chain([
                t.calculator,
                t.stop_watch,
                t.count_down,
                t.alarm,
                t.calendar,
                t.date,
                t.photos,
                t.videos,
                t.favourites,
                t.time_is_up,
                t.charge_me,
                t.bye,
            ]) {
                assert!(BIG.width(text) <= W - 16, "{text}");
            }
        }
    }
}
