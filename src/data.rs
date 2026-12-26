use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::clipboard::app_data_dir;

pub const EMOJI_GROUPS: &[(emojis::Group, &str, &str)] = &[
    (emojis::Group::SmileysAndEmotion, "😀", "Smileys"),
    (emojis::Group::PeopleAndBody, "👋", "People"),
    (emojis::Group::AnimalsAndNature, "🐻", "Nature"),
    (emojis::Group::FoodAndDrink, "🍕", "Food"),
    (emojis::Group::TravelAndPlaces, "✈️", "Travel"),
    (emojis::Group::Activities, "⚽", "Activities"),
    (emojis::Group::Objects, "💡", "Objects"),
    (emojis::Group::Symbols, "❤️", "Symbols"),
    (emojis::Group::Flags, "🏁", "Flags"),
];

pub const SKIN_TONE_SWATCHES: &[&str] = &["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"];

pub fn apply_skin_tone(emoji: &'static emojis::Emoji, tone_idx: usize) -> &'static str {
    if tone_idx == 0 {
        return emoji.as_str();
    }
    emoji
        .skin_tones()
        .and_then(|mut it| it.nth(tone_idx))
        .map(|e| e.as_str())
        .unwrap_or_else(|| emoji.as_str())
}

pub const EMOJI_COMBOS: &[(&str, &str)] = &[
    ("✨💖✨", "sparkle heart aesthetic cute"),
    ("🔥🚀", "fire rocket launch hype"),
    ("😭🙏", "please cry pray begging"),
    ("💀😭", "dead laughing skull crying"),
    ("🥹👉👈", "shy please cute fingers"),
    ("🎉🥳", "party celebrate congrats"),
    ("💯🔥", "hundred fire lit"),
    ("🫶✨", "heart hands love sparkle"),
    ("🤝✨", "deal handshake agree"),
    ("👀🍿", "drama watching popcorn"),
    ("🧠💡", "idea smart brain lightbulb"),
    ("🧠💥", "mind blown explosion"),
    ("☕💻", "coding work coffee dev"),
    ("☕😴", "tired morning coffee"),
    ("🌙✨", "night moon stars aesthetic"),
    ("🌸🦋", "spring aesthetic flower butterfly"),
    ("⚡🔥", "energy fast power"),
    ("❤️‍🔥", "heart on fire passion"),
    ("🫂💙", "hug comfort support"),
    ("🎵🎧", "music listening vibes"),
    ("🌧️🎧", "rain lofi chill vibes"),
    ("🚩🚩", "red flags warning"),
    ("💅✨", "slay nails sass"),
    ("🤌✨", "chefs kiss perfection"),
    ("😤💪", "grind workout determined"),
    ("👏🔥", "applause bravo amazing"),
    ("📈🚀", "stonks growth up"),
    ("📉😭", "crash down sad"),
    ("🎂🎈", "birthday cake celebration"),
    ("🌅✨", "sunrise aesthetic morning"),
    ("🐾💛", "pets dog cat love"),
    ("🎮🕹️", "gaming controller play"),
    ("📸✨", "photo camera aesthetic"),
    ("🍕🥤", "pizza snack food"),
    ("🫡✨", "salute respect yes sir"),
    ("😎🤏", "cool sunglasses smooth"),
];

pub struct CategoryList {
    pub name: &'static str,
    pub icon: &'static str,
    pub items: &'static [(&'static str, &'static str)], // (display, search keywords)
}

pub const KAOMOJI_CATEGORIES: &[CategoryList] = &[
    CategoryList {
        name: "ASCII",
        icon: ":-)",
        items: &[
            (":-)", "smile happy classic"),
            (":)", "smile simple"),
            (":D", "grin laugh big smile"),
            ("XD", "laughing hard lol"),
            ("xD", "laughing lol"),
            (";-)", "wink classic"),
            (";)", "wink"),
            (":-P", "tongue playful"),
            (":P", "tongue silly"),
            (":3", "cat smile cute"),
            (":-O", "surprised shock"),
            (":O", "shock gasp"),
            (":-(", "sad frown"),
            (":'(", "crying tear sad"),
            (":-/", "unsure skeptical meh"),
            (":/", "skeptical awkward"),
            (":-|", "neutral blank"),
            ("B-)", "cool sunglasses"),
            ("O_o", "confused raised eyebrow"),
            ("o_O", "confused wide eye"),
            (">_<", "frustrated cringe"),
            ("^_^", "happy anime smile"),
            ("^o^", "excited cheer"),
            ("-_-", "unimpressed tired"),
            ("T_T", "crying tears"),
            (";_;", "crying sad"),
            (">:)", "evil smirk"),
            ("<3", "heart love"),
            ("</3", "broken heart"),
            ("o7", "salute respect"),
            ("\\o/", "cheer hooray hands up"),
            ("=^.^=", "cat cute"),
        ],
    },
    CategoryList {
        name: "Classic",
        icon: "¯\\_(ツ)_/¯",
        items: &[
            ("¯\\_(ツ)_/¯", "shrug dunno whatever"),
            ("¯\\_( ͡° ͜ʖ ͡°)_/¯", "lenny shrug"),
            ("(╯°□°）╯︵ ┻━┻", "table flip angry rage"),
            ("┻━┻ ︵ヽ(`Д´)ﾉ︵ ┻━┻", "double table flip"),
            ("┬─┬ノ( º _ ºノ)", "put table back calm"),
            ("( ͡° ͜ʖ ͡°)", "lenny smirk"),
            ("( ͡~ ͜ʖ ͡°)", "lenny wink"),
            ("ಠ_ಠ", "disapproval stare judge"),
            ("ಠ益ಠ", "angry stare"),
            ("ʕ•ᴥ•ʔ", "bear cute"),
            ("(づ｡◕‿‿◕｡)づ", "hug love give"),
            ("༼ つ ◕_◕ ༽つ", "give pls energy"),
            ("(☞ﾟヮﾟ)☞", "point ayy right"),
            ("☜(ﾟヮﾟ☜)", "point left"),
            ("(ง'̀-'́)ง", "fight boxing ready"),
            ("♪~ ᕕ(ᐛ)ᕗ", "happy walk dance"),
            ("┌(▀Ĺ̯▀)┐", "cool deal with it"),
            ("( •_•)>⌐■-■", "sunglasses cool"),
            ("(⌐■_■)", "deal with it shades"),
        ],
    },
    CategoryList {
        name: "Happy",
        icon: "(＾▽＾)",
        items: &[
            ("(＾▽＾)", "smile happy"),
            ("(✿◠‿◠)", "flower happy cute"),
            ("ヽ(>∀<☆)ノ", "cheer excited"),
            ("(≧◡≦)", "joy blush"),
            ("(*^▽^*)", "grin happy"),
            ("(o^▽^o)", "cheerful"),
            ("٩(◕‿◕｡)۶", "yay celebrate"),
            ("\\(^o^)/", "hooray cheer"),
            ("(っ˘ω˘ς )", "cozy bliss"),
            ("☆*:.｡.o(≧▽≦)o.｡.:*☆", "sparkle party"),
            ("(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧", "magic sparkle"),
            ("(*≧∀≦*)", "super happy"),
            ("(ﾉ´ヮ`)ﾉ*: ･ﾟ", "confetti joy"),
            ("╰(*°▽°*)╯", "excited yay"),
            ("ヽ(•‿•)ノ", "happy waves"),
        ],
    },
    CategoryList {
        name: "Love",
        icon: "(♥ω♥)",
        items: &[
            ("(♥ω♥*)", "heart eyes love"),
            ("(♡°▽°♡)", "adore heart"),
            ("(っ´▽`)っ", "hug warm"),
            ("(づ￣ ³￣)づ", "kiss hug"),
            ("♡( ◡‿◡ )", "sweet love"),
            ("(*˘︶˘*).｡.:*♡", "dreamy love"),
            ("(灬º‿º灬)♡", "blush crush"),
            ("(っ◔◡◔)っ ♥", "giving heart cute"),
            ("(｡♥‿♥｡)", "in love"),
            ("(´ε｀ )♡", "kiss love"),
            ("( ˘ ³˘)♥", "smooch kiss"),
        ],
    },
    CategoryList {
        name: "Cute",
        icon: "(uwu)",
        items: &[
            ("(｡•́︿•̀｡)", "pout cute"),
            ("(◕‿◕✿)", "flower cute"),
            ("(っ.❛ ᴗ ❛.)っ", "soft hug"),
            ("ʕ ⊃･ ◡ ･ ʔ⊃", "bear hug cute"),
            ("(⁄ ⁄•⁄ω⁄•⁄ ⁄)", "shy blush embarrassed"),
            ("(*/ω＼*)", "hiding shy"),
            ("👉👈 (｡•́‿•̀｡)", "shy nervous"),
            ("(ᵔᴥᵔ)", "happy puppy cute"),
            ("(•̀ᴗ•́)و ̑̑", "you got this cheer"),
            ("★~(◠‿◕✿)", "wink star cute"),
            ("(´｡• ᵕ •｡`)", "gentle smile"),
        ],
    },
    CategoryList {
        name: "Sad",
        icon: "(╥﹏╥)",
        items: &[
            ("(╥﹏╥)", "cry sad"),
            ("(っ˘̩╭╮˘̩)っ", "sad hug"),
            ("｡ﾟ(ﾟ´Д｀ﾟ)ﾟ｡", "bawling tears"),
            ("(ノД`)・゜・。", "crying sob"),
            ("(´；ω；`)", "teary sad"),
            ("(个_个)", "down gloomy"),
            ("(´-ω-`)", "sigh tired"),
            ("(｡•́_•̀｡)", "disappointed"),
            ("(ಥ﹏ಥ)", "tears emotional"),
            ("(っ- ‸ – ς)", "sad pout"),
            ("o(〒﹏〒)o", "crying hard"),
        ],
    },
    CategoryList {
        name: "Angry",
        icon: "(╬ಠ益ಠ)",
        items: &[
            ("(╬ಠ益ಠ)", "furious mad angry"),
            ("(ノಠ益ಠ)ノ彡┻━┻", "rage table flip"),
            ("(҂` ﾛ ´)凸", "angry mad"),
            ("(◣_◢)", "glare evil angry"),
            ("٩(╬ʘ益ʘ╬)۶", "screaming rage"),
            ("(ง •̀_•́)ง", "fight determined"),
            ("(；￣Д￣)", "annoyed what"),
            ("(¬_¬)", "side eye annoyed"),
            ("(¬_¬\")", "unimpressed sweat"),
            ("(-_-メ)", "irritated vein"),
        ],
    },
    CategoryList {
        name: "Shock",
        icon: "(°ロ°)",
        items: &[
            ("(°ロ°) !", "shock surprised"),
            ("(⊙_⊙;)", "nervous sweat"),
            ("(×_×;)", "dead dizzy"),
            ("(；一_一)", "unimpressed sigh"),
            ("Σ(°△°|||)", "horrified gasp"),
            ("(°o°)", "oh surprise"),
            ("w(°ｏ°)w", "whoa amazed"),
            ("(・_・;)", "awkward sweat"),
            ("(－_－) zzZ", "sleep tired"),
            ("(－‸ლ)", "facepalm"),
            ("(?_?)", "confused question"),
        ],
    },
    CategoryList {
        name: "Animals",
        icon: "(=^･ω･^=)",
        items: &[
            ("(=^･ω･^=)", "cat kitty"),
            ("(=^･ｪ･^=)", "cat whiskers"),
            ("/ᐠ｡ꞈ｡ᐟ\\", "cute cat"),
            ("ʕ•ᴥ•ʔ", "bear"),
            ("ʕ •́؈•̀ ₎", "confused bear"),
            ("(\\_/)\n( •_•)\n/ >🥕", "bunny rabbit carrot"),
            ("U・ᴥ・U", "dog puppy"),
            ("▼・ᴥ・▼", "dog ears"),
            ("(・⊝・)", "bird owl"),
            ("(´・(oo)・｀)", "pig"),
            ("/╲/\\╭(ఠఠ益ఠఠ)╮/\\╱\\", "spider"),
            ("><(((º>", "fish"),
            ("( •_•)σ", "poke"),
        ],
    },
    CategoryList {
        name: "Actions",
        icon: "━☆ﾟ.*",
        items: &[
            ("༼ つ ◕_◕ ༽つ━☆ﾟ.*･｡ﾟ", "magic wand spell"),
            ("(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧", "throwing sparkles"),
            ("┬┴┬┴┤(･_├┬┴┬┴", "peeking hiding wall"),
            ("ε=ε=ε=┌(;*´Д`)ﾉ", "running away fast"),
            ("_(┐「ε:)_", "lazy flop lying down"),
            ("(っ´ω`)ﾉ(╥ω╥)", "patting head comfort"),
            ("( ^^) _旦~~", "offering tea coffee"),
            ("♪┏(・o･)┛♪┗ ( ･o･) ┓♪", "dancing music party"),
            ("▄︻デ══━一", "pew pew laser"),
            ("•─────•°•❀•°•─────•", "divider flower border"),
            ("⋆ ˚｡⋆୨୧˚ ˚୨୧⋆｡˚ ⋆", "divider bow sparkle"),
        ],
    },
];

pub const SYMBOL_CATEGORIES: &[CategoryList] = &[
    CategoryList {
        name: "General",
        icon: "©",
        items: &[
            ("©", "copyright"), ("®", "registered"), ("™", "trademark"),
            ("§", "section"), ("¶", "pilcrow paragraph"), ("†", "dagger"),
            ("‡", "double dagger"), ("•", "bullet dot"), ("◦", "white bullet"),
            ("…", "ellipsis dots"), ("—", "em dash"), ("–", "en dash"),
            ("«", "left guillemet"), ("»", "right guillemet"), ("°", "degree"),
            ("′", "prime feet"), ("″", "double prime inches"), ("№", "numero"),
            ("✓", "check mark"), ("✔", "heavy check"), ("✕", "cross"),
            ("✗", "ballot x"), ("★", "black star"), ("☆", "white star"),
            ("⌘", "command mac"), ("⌥", "option alt"), ("⇧", "shift"),
            ("⏎", "return enter"), ("⌫", "backspace"), ("⎋", "escape"),
        ],
    },
    CategoryList {
        name: "Currency",
        icon: "€",
        items: &[
            ("$", "dollar"), ("€", "euro"), ("£", "pound sterling"),
            ("¥", "yen yuan"), ("₹", "rupee inr"), ("₩", "won krw"),
            ("₽", "ruble"), ("₺", "lira"), ("฿", "baht"),
            ("₿", "bitcoin btc"), ("¢", "cent"), ("₴", "hryvnia"),
            ("₪", "shekel"), ("₫", "dong"), ("₱", "peso"),
        ],
    },
    CategoryList {
        name: "Math",
        icon: "∑",
        items: &[
            ("±", "plus minus"), ("×", "multiply times"), ("÷", "divide"),
            ("≠", "not equal"), ("≈", "approx"), ("≡", "identical"),
            ("≤", "less equal"), ("≥", "greater equal"), ("∞", "infinity"),
            ("√", "square root"), ("∛", "cube root"), ("∑", "sum sigma"),
            ("∏", "product pi"), ("∫", "integral"), ("∂", "partial derivative"),
            ("∇", "nabla del"), ("∈", "element of in"), ("∉", "not element"),
            ("⊂", "subset"), ("∪", "union"), ("∩", "intersection"),
            ("∅", "empty set"), ("∀", "for all"), ("∃", "exists"),
            ("¬", "not logic"), ("∧", "and logic"), ("∨", "or logic"),
            ("∴", "therefore"), ("∵", "because"), ("∝", "proportional"),
            ("½", "half"), ("⅓", "third"), ("¼", "quarter"), ("¾", "three quarters"),
            ("²", "squared"), ("³", "cubed"), ("ⁿ", "power n"),
        ],
    },
    CategoryList {
        name: "Arrows",
        icon: "→",
        items: &[
            ("←", "left arrow"), ("↑", "up arrow"), ("→", "right arrow"),
            ("↓", "down arrow"), ("↔", "left right arrow"), ("↕", "up down arrow"),
            ("↖", "up left"), ("↗", "up right"), ("↘", "down right"), ("↙", "down left"),
            ("⇐", "double left"), ("⇒", "double right implies"), ("⇔", "iff double"),
            ("↩", "return hook left"), ("↪", "hook right"), ("↻", "clockwise reload"),
            ("↺", "counterclockwise undo"), ("⇄", "swap arrows"), ("➜", "heavy right"),
        ],
    },
    CategoryList {
        name: "Greek",
        icon: "Ω",
        items: &[
            ("α", "alpha"), ("β", "beta"), ("γ", "gamma"), ("δ", "delta"),
            ("ε", "epsilon"), ("ζ", "zeta"), ("η", "eta"), ("θ", "theta"),
            ("λ", "lambda"), ("μ", "mu micro"), ("π", "pi"), ("ρ", "rho"),
            ("σ", "sigma"), ("τ", "tau"), ("φ", "phi"), ("ψ", "psi"), ("ω", "omega"),
            ("Γ", "capital gamma"), ("Δ", "capital delta"), ("Θ", "capital theta"),
            ("Λ", "capital lambda"), ("Π", "capital pi"), ("Σ", "capital sigma"),
            ("Φ", "capital phi"), ("Ψ", "capital psi"), ("Ω", "capital omega ohm"),
        ],
    },
];

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RecentsStore {
    pub emojis: Vec<String>,
    pub kaomoji: Vec<String>,
    pub symbols: Vec<String>,
}

impl RecentsStore {
    fn path() -> PathBuf {
        app_data_dir().join("recents.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn push_emoji(&mut self, val: &str) {
        Self::push_list(&mut self.emojis, val, 32);
        self.save();
    }

    pub fn push_kaomoji(&mut self, val: &str) {
        Self::push_list(&mut self.kaomoji, val, 16);
        self.save();
    }

    pub fn push_symbol(&mut self, val: &str) {
        Self::push_list(&mut self.symbols, val, 32);
        self.save();
    }

    fn push_list(list: &mut Vec<String>, val: &str, max: usize) {
        list.retain(|x| x != val);
        list.insert(0, val.to_owned());
        list.truncate(max);
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), json);
        }
    }
}