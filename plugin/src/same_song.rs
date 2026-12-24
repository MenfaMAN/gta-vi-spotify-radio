//! Whether a song Spotify found is the one the game's radio is playing. The game gives a title and an artist as
//! it writes them; Spotify has the same song many times over: remastered, live, sung by somebody else, sped up.
//! Only a sure match counts: the same title, the same main artist, and the same recording. When there is none,
//! nothing is chosen: a wrong song in somebody's Liked Songs is worse than none.

use serde_json::Value;

/// A song of a search's answer, as far as choosing needs it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    pub uri: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    /// The album is a collection of all sorts.
    pub collection: bool,
}

/// The songs in the answer of `GET /search`, in Spotify's order. Those it says cannot be played are left out.
pub fn read(answer: &Value) -> Vec<Found> {
    let song = |item: &Value| {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let song = Found {
            uri: text(&item["uri"]),
            title: text(&item["name"]),
            artists: item["artists"].as_array().map(|artists| artists.iter().map(|artist| text(&artist["name"])).filter(|name| !name.is_empty()).collect()).unwrap_or_default(),
            album: text(&item["album"]["name"]),
            collection: item["album"]["album_type"].as_str() == Some("compilation"),
        };
        (song.uri.starts_with("spotify:track:") && item["is_playable"].as_bool() != Some(false)).then_some(song)
    };
    answer["tracks"]["items"].as_array().map(|items| items.iter().filter_map(song).collect()).unwrap_or_default()
}

/// Of `found` those that surely are `title` by `artist`, the plain studio version first.
pub fn sure<'a>(title: &str, artist: &str, found: &'a [Found]) -> Vec<&'a Found> {
    let wanted = Title::read(title);
    let mut sure: Vec<((u8, bool), &Found)> = found
        .iter()
        .filter_map(|song| {
            let theirs = Title::read(&song.title);
            let same = !wanted.words.is_empty() && theirs.words == wanted.words && theirs.versions == wanted.versions;
            // A concert's or a karaoke record's songs do not always say so in their own titles.
            let other_recording = wanted.versions.is_empty() && not_the_studios(&song.album);
            (same && !other_recording && same_artist(artist, song, &theirs)).then_some(((theirs.mark, song.collection), song))
        })
        .collect();
    // Alike, Spotify's own order stays.
    sure.sort_by_key(|(rank, _)| *rank);
    sure.into_iter().map(|(_, song)| song).collect()
}

/// What Spotify is asked, one after the other until a sure match is there.
pub fn questions(title: &str, artist: &str) -> [String; 2] {
    let quiet = |text: &str| text.chars().map(|letter| if letter == ':' || letter == '"' { ' ' } else { letter }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    let (title, artist) = (quiet(&without_guests(title)), quiet(&without_guests(artist)));
    [format!("track:{title} artist:{artist}"), format!("{title} {artist}")]
}

/// A title taken apart: what it is called, and which recording of it this is.
#[derive(Debug, PartialEq)]
struct Title {
    words: Vec<String>,
    /// What makes it another recording than the plain one ("live", "x remix"), each in plain words, in order.
    versions: Vec<String>,
    /// How far from the plain title a word on the same recording is: remastered 1, a single's or radio's cut 2, a
    /// longer cut 3.
    mark: u8,
    /// Who else is said to be on it.
    guests: Vec<Vec<String>>,
}

enum Part {
    Guests(Vec<String>),
    Mark(u8),
    Version(String),
    /// A part of the name itself.
    Name,
}

impl Title {
    fn read(text: &str) -> Title {
        let mut title = Title { words: Vec::new(), versions: Vec::new(), mark: 0, guests: Vec::new() };
        let mut outside = String::new();
        for (at, piece) in dashed(text).into_iter().enumerate() {
            for (bracketed, piece) in bracketed(&piece) {
                if bracketed || at > 0 {
                    match part(&piece) {
                        Part::Guests(names) => title.guests.push(names),
                        Part::Mark(mark) => title.mark = title.mark.max(mark),
                        Part::Version(version) => title.versions.push(version),
                        Part::Name => outside += &format!(" {piece} "),
                    }
                } else {
                    outside += &format!(" {piece} ");
                }
            }
        }
        let (name, guests) = guests_in(&outside);
        title.words = words(&name);
        title.guests.extend(guests);
        // All of it stood in brackets ("(Live)"): then that is the name.
        if title.words.is_empty() {
            return Title { words: words(text), versions: Vec::new(), mark: 0, guests: Vec::new() };
        }
        title.versions.sort();
        title.versions.dedup();
        title
    }
}

/// The text cut at its dashes: "Name - Remastered 2011". A dash inside a word or a bracket is none.
fn dashed(text: &str) -> Vec<String> {
    let (mut pieces, mut piece, mut depth) = (Vec::new(), String::new(), 0i32);
    let letters: Vec<char> = text.chars().collect();
    for (at, letter) in letters.iter().enumerate() {
        match letter {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = (depth - 1).max(0),
            _ => {}
        }
        let alone = |at: Option<&char>| at.is_none_or(|letter| letter.is_whitespace());
        let dash = matches!(letter, '-' | '\u{2013}' | '\u{2014}') && depth == 0 && at > 0 && alone(letters.get(at - 1)) && alone(letters.get(at + 1));
        if dash {
            pieces.push(std::mem::take(&mut piece));
        } else {
            piece.push(*letter);
        }
    }
    pieces.push(piece);
    pieces
}

/// The text as pieces outside brackets (false) and inside them (true), in order.
fn bracketed(text: &str) -> Vec<(bool, String)> {
    let (mut pieces, mut piece, mut depth) = (Vec::new(), String::new(), 0);
    for letter in text.chars() {
        match letter {
            '(' | '[' | '{' => {
                if depth == 0 {
                    pieces.push((false, std::mem::take(&mut piece)));
                } else {
                    piece.push(' ');
                }
                depth += 1;
            }
            ')' | ']' | '}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    pieces.push((true, std::mem::take(&mut piece)));
                }
            }
            letter => piece.push(letter),
        }
    }
    // A bracket never closed is read as one that is.
    pieces.push((depth > 0, piece));
    pieces.retain(|(_, piece)| !piece.trim().is_empty());
    pieces
}

/// Words that make another recording of a song.
const OTHER: [&str; 47] = [
    "live", "karaoke", "cover", "covered", "tribute", "sped", "slowed", "speed", "nightcore", "instrumental", "instrumentals", "acoustic", "remix", "remixed", "rmx", "mix", "demo", "reverb", "8d", "rework", "reworked", "rerecorded", "version", "dub", "bootleg", "mashup", "medley", "reprise", "session",
    "sessions", "unplugged", "orchestral", "piano", "lullaby", "workout", "acapella", "cappella", "chopped", "screwed", "flip", "vip", "originally", "parody", "refix", "stripped", "edit", "concert",
];
/// What says the same recording, by its cut.
const CUTS: [(&str, u8); 26] = [
    ("explicit", 1), ("explicit version", 1), ("clean", 1), ("clean version", 1), ("mono", 1), ("stereo", 1), ("mono version", 1), ("stereo version", 1), ("original", 1), ("original version", 1), ("original mix", 1), ("album version", 1), ("lp version", 1), ("main version", 1), ("studio version", 1),
    ("bonus track", 1), ("single", 2), ("single version", 2), ("single edit", 2), ("single mix", 2), ("radio edit", 2), ("radio version", 2), ("radio mix", 2), ("extended mix", 3), ("extended version", 3), ("extended", 3),
];
/// What a "with" in brackets leads to when it is no guest: "Stay (With Me)".
const NO_GUEST: [&str; 14] = ["you", "me", "us", "him", "her", "them", "it", "the", "a", "my", "your", "no", "love", "or"];

/// What a piece in brackets, or after a dash, says.
fn part(text: &str) -> Part {
    let words = words(text);
    let joined = words.join(" ");
    let is = |word: &str| words.iter().any(|one| one == word);
    let guests = matches!(words.first().map(String::as_str), Some("feat" | "ft" | "featuring")) || (words.len() > 1 && words[0] == "with" && !NO_GUEST.contains(&words[1].as_str()));
    if words.is_empty() {
        return Part::Mark(0);
    }
    if guests {
        return Part::Guests(words[1..].to_vec());
    }
    if let Some((_, mark)) = CUTS.iter().find(|(cut, _)| *cut == joined) {
        return Part::Mark(*mark);
    }
    let year = |word: &String| word.len() == 4 && word.bytes().all(|letter| letter.is_ascii_digit());
    let remastered = words.iter().any(|word| word.starts_with("remaster"));
    // "2015 Mix", "2011 Remastered Version": the old recording, mixed or cleaned anew.
    let anew = (remastered || words.iter().any(year)) && words.iter().all(|word| year(word) || word.starts_with("remaster") || ["mix", "version", "digital", "digitally", "stereo", "mono", "original", "album", "single", "edition"].contains(&word.as_str()));
    if anew {
        return Part::Mark(1);
    }
    if words.iter().any(|word| OTHER.contains(&word.as_str())) || joined.contains("re recorded") || joined.contains("made famous") || joined.contains("in the style of") {
        return Part::Version(joined);
    }
    // "2011 Remaster of the single", "From the Motion Picture ...".
    let film = words[0] == "from" && (["soundtrack", "motion", "film", "movie", "series"].iter().any(|word| is(word)) || text.contains(['"', '\u{201c}', '\u{201d}']));
    if remastered || film || joined == "original motion picture soundtrack" {
        return Part::Mark(1);
    }
    Part::Name
}

/// A name without the guests said after it, and those: "Calvin Harris feat. Rihanna". ("With" is only read so in
/// brackets: outside them it is too often a part of the name.)
fn guests_in(text: &str) -> (String, Vec<Vec<String>>) {
    let pieces: Vec<&str> = text.split_whitespace().collect();
    let at = pieces.iter().enumerate().skip(1).find(|(_, piece)| matches!(piece.trim_end_matches('.').to_lowercase().as_str(), "feat" | "ft" | "featuring")).map(|(at, _)| at);
    match at {
        Some(at) if at + 1 < pieces.len() => (pieces[..at].join(" "), vec![words(&pieces[at + 1..].join(" "))]),
        _ => (text.to_string(), Vec::new()),
    }
}

/// The text as it is best looked for: without its guests, in brackets or out of them.
fn without_guests(text: &str) -> String {
    let kept: Vec<String> = bracketed(text).into_iter().filter(|(inside, piece)| !(*inside && matches!(part(piece), Part::Guests(_)))).map(|(_, piece)| piece.trim().to_string()).collect();
    guests_in(&kept.join(" ")).0
}

/// An album of a concert, or of others singing.
fn not_the_studios(album: &str) -> bool {
    let words = words(album);
    let joined = format!(" {} ", words.join(" "));
    let sung_there = [" live at ", " live from ", " live in ", " in concert ", " unplugged ", " karaoke ", " tribute to ", " in the style of ", " made famous "].iter().any(|said| joined.contains(said) && !joined.contains(&format!(" we{said}")) && !joined.contains(&format!(" i{said}")));
    sung_there || (words.len() > 1 && words.last().is_some_and(|word| word == "live")) || bracketed(album).iter().any(|(inside, piece)| *inside && matches!(part(piece), Part::Version(version) if version.split(' ').any(|word| word == "live")))
}

/// The one `wanted` names first is the song's first artist too.
fn same_artist(wanted: &str, song: &Found, title: &Title) -> bool {
    let theirs: Vec<Vec<String>> = song.artists.iter().map(|artist| name(artist)).collect();
    let Some(first) = theirs.first().filter(|first| !first.is_empty()) else {
        return false;
    };
    let main = without_guests(wanted);
    if name(wanted) == *first || name(&main) == *first || by_their_last_names(&name(&main), first) {
        return true;
    }
    // Several, as one text: "Silk Sonic, Bruno Mars", "Calvin Harris & Dua Lipa". Each of them has to be there, or
    // half of a duo's name would do for the whole of it.
    let several: Vec<Vec<String>> = apart(&main).iter().map(|one| name(one)).filter(|one| !one.is_empty()).collect();
    let there = |one: &Vec<String>| theirs.contains(one) || title.guests.iter().any(|guests| guests.windows(one.len()).any(|some| some == one.as_slice()));
    several.len() > 1 && several.contains(first) && several.iter().all(there)
}

/// Two or more named by their last names alone, and each with one first name on Spotify: "Hall & Oates" are its
/// "Daryl Hall & John Oates".
fn by_their_last_names(short: &[String], full: &[String]) -> bool {
    let (short, full): (Vec<_>, Vec<_>) = (short.split(|word| word == "and").collect(), full.split(|word| word == "and").collect());
    short.len() > 1 && short.len() == full.len() && short.iter().zip(&full).all(|(short, full)| short.len() == 1 && full.len() == 2 && full[1] == short[0])
}

/// The names in a text that holds several.
fn apart(text: &str) -> Vec<String> {
    let mut names = vec![String::new()];
    for piece in text.replace([',', ';', '/', '&', '+'], " , ").split_whitespace() {
        if matches!(piece.trim_end_matches('.').to_lowercase().as_str(), "," | "and" | "x" | "vs" | "with") {
            names.push(String::new());
        } else if let Some(name) = names.last_mut() {
            *name += &format!(" {piece}");
        }
    }
    names
}

/// An artist's name in plain words, without a leading "The".
fn name(text: &str) -> Vec<String> {
    let mut words = words(text);
    if words.len() > 1 && words[0] == "the" {
        words.remove(0);
    }
    words
}

/// A text in plain words: small letters without accents, no signs, "&" and "'n'" as "and".
fn words(text: &str) -> Vec<String> {
    let letters: Vec<char> = text.chars().collect();
    let mut out = String::new();
    for (at, letter) in letters.iter().enumerate() {
        let before = at.checked_sub(1).and_then(|at| letters.get(at));
        let within = before.is_some_and(|letter| letter.is_alphanumeric()) && letters.get(at + 1).is_some_and(|letter| letter.is_alphanumeric());
        match letter {
            '\'' | '\u{2018}' | '\u{2019}' | '\u{2032}' | '`' | '\u{b4}' | '\u{2bc}' => {}
            '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200f}' => {}
            '&' | '+' => out += " and ",
            // "N.W.A." and "NWA" are one name; the dot of "St.Vincent" stands for a space.
            '.' if before.is_some_and(|letter| letter.is_alphanumeric()) && at.checked_sub(2).and_then(|at| letters.get(at)).is_none_or(|letter| !letter.is_alphanumeric()) => {}
            '$' if letters.get(at + 1).is_some_and(|letter| letter.is_alphanumeric()) || within => out.push('s'),
            '!' if within => out.push('i'),
            letter if letter.is_alphanumeric() => {
                for small in letter.to_lowercase() {
                    match plain(small) {
                        "" => out.push(small),
                        plain => out += plain,
                    }
                }
            }
            _ => out.push(' '),
        }
    }
    out.split_whitespace()
        .map(|word| match word {
            "n" => "and",
            "pt" => "part",
            word => word,
        })
        .map(str::to_string)
        .collect()
}

/// A letter without its accent; empty when it has none.
fn plain(letter: char) -> &'static str {
    match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ'..='ặ' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ'..='ệ' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ỉ' | 'ị' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ọ'..='ợ' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ụ'..='ự' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' | 'ỳ'..='ỹ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn song(title: &str, artists: &[&str], album: &str) -> Found {
        Found { uri: format!("spotify:track:{title} / {album}"), title: title.into(), artists: artists.iter().map(|artist| artist.to_string()).collect(), album: album.into(), collection: false }
    }

    /// The title and album of what is chosen for a song of the game's, "" when nothing is.
    fn chosen(title: &str, artist: &str, found: &[Found]) -> String {
        sure(title, artist, found).first().map(|song| format!("{} / {}", song.title, song.album)).unwrap_or_default()
    }

    #[test]
    fn a_plain_studio_version_is_chosen_before_every_other() {
        let artist = &["Eurythmics", "Annie Lennox", "Dave Stewart"];
        let title = "Sweet Dreams (Are Made of This)";
        let live = song("Sweet Dreams (Are Made of This) - Live", artist, "Live 1983-1989");
        let quiet_live = song(title, artist, "Peace Tour: Live at the Arena");
        let remaster = song("Sweet Dreams (Are Made of This) - 2005 Remaster", artist, "Ultimate Collection");
        let edit = song("Sweet Dreams (Are Made of This) - Radio Edit", artist, "Hits");
        let plain = song(title, artist, "Sweet Dreams");
        let karaoke = song("Sweet Dreams (Are Made of This) [Karaoke Version]", &["Party Tyme Karaoke"], "Party Tyme");
        let cover = song(title, &["Marilyn Manson"], "Smells Like Children");
        let sped = song("Sweet Dreams (Are Made of This) - Sped Up", artist, "Sped Up");
        let all = [live.clone(), quiet_live.clone(), edit.clone(), remaster.clone(), karaoke.clone(), cover.clone(), sped.clone(), plain];
        assert_eq!(chosen("SWEET DREAMS (ARE MADE OF THIS)", "EURYTHMICS", &all), "Sweet Dreams (Are Made of This) / Sweet Dreams");
        assert_eq!(sure(title, "Eurythmics", &all).len(), 3);
        // Without the plain one the same recording cleaned up will do, then its radio cut; never another recording.
        assert_eq!(chosen(title, "Eurythmics", &[edit, remaster]), "Sweet Dreams (Are Made of This) - 2005 Remaster / Ultimate Collection");
        assert_eq!(chosen(title, "Eurythmics", &[live, quiet_live, karaoke, cover, sped]), "");
    }

    #[test]
    fn a_record_of_its_own_goes_before_a_collection() {
        let hits = Found { collection: true, ..song("Africa", &["TOTO"], "Now That's 80s") };
        assert_eq!(chosen("Africa", "Toto", &[hits, song("Africa", &["TOTO"], "Toto IV")]), "Africa / Toto IV");
    }

    #[test]
    fn the_same_name_written_otherwise_is_the_same() {
        for (title, artist, theirs, by) in [
            ("Déjà Vu", "Beyonce feat. Jay-Z", "Deja Vu (feat. Jay-Z)", &["Beyoncé", "JAY-Z"][..]),
            ("Don't Stop 'Til You Get Enough", "Michael Jackson", "Don\u{2019}t Stop \u{2019}Til You Get Enough", &["Michael Jackson"]),
            ("Rock & Roll", "Led Zeppelin", "Rock and Roll - Remaster", &["Led Zeppelin"]),
            ("Sweet Child O' Mine", "Guns N' Roses", "Sweet Child O' Mine", &["Guns N\u{2019} Roses"]),
            ("Straight Outta Compton", "NWA", "Straight Outta Compton", &["N.W.A."]),
            ("Blinding Lights", "Weeknd", "Blinding Lights", &["The Weeknd"]),
            ("This Is What You Came For", "Calvin Harris feat. Rihanna", "This Is What You Came For (feat. Rihanna)", &["Calvin Harris", "Rihanna"]),
            ("One Kiss", "Calvin Harris & Dua Lipa", "One Kiss (with Dua Lipa)", &["Calvin Harris", "Dua Lipa"]),
            ("One Kiss", "Dua Lipa, Calvin Harris", "One Kiss", &["Calvin Harris", "Dua Lipa"]),
            ("American Girl", "Tom Petty & The Heartbreakers", "American Girl", &["Tom Petty and the Heartbreakers"]),
            ("Praise the Lord (Da Shine) ft. Skepta", "A$AP Rocky", "Praise The Lord (Da Shine) (feat. Skepta)", &["A$AP Rocky", "Skepta"]),
            ("Thunderstruck", "AC/DC", "Thunderstruck", &["AC/DC"]),
            ("Tik Tok", "Kesha", "TiK ToK", &["Ke$ha"]),
            ("Conga", "Gloria Estefan and Miami Sound Machine", "Conga", &["Gloria Estefan", "Miami Sound Machine"]),
            ("Maneater", "Hall & Oates", "Maneater", &["Daryl Hall & John Oates"]),
            ("Судно", "Молчат Дома", "Судно (Борис Рыжий)", &["Nobody"]),
        ] {
            let found = [song(theirs, by, "Album")];
            assert_eq!(!chosen(title, artist, &found).is_empty(), by != ["Nobody"], "{title} by {artist} against {theirs} by {by:?}");
        }
    }

    #[test]
    fn what_is_not_surely_the_same_is_left() {
        for (title, artist, theirs, by) in [
            // Another part, another song with more to its name, a word less.
            ("Another Brick in the Wall (Part 2)", "Pink Floyd", "Another Brick in the Wall, Pt. 1", &["Pink Floyd"][..]),
            ("Hello", "Adele", "Hello Again", &["Adele"]),
            ("Stay", "Rihanna", "Stay (With Me)", &["Rihanna"]),
            // Sung by somebody else, or by half of them; the right one only as a guest.
            ("Hallelujah", "Leonard Cohen", "Hallelujah", &["Jeff Buckley"]),
            ("Mrs. Robinson", "Simon & Garfunkel", "Mrs. Robinson", &["Simon"]),
            ("Soul Man", "Sam & Dave", "Soul Man", &["Sam Smith & Dave"]),
            ("Maneater", "Hall & Oates", "Maneater", &["Hall & John Oates"]),
            ("Umbrella", "Rihanna", "Umbrella", &["DJ Somebody", "Rihanna"]),
            ("Mr. Brightside", "The Killers", "Mr. Brightside", &["The Killers Tribute Band"]),
            // Another recording by the same one.
            ("Love Story", "Taylor Swift", "Love Story (Taylor\u{2019}s Version)", &["Taylor Swift"]),
            ("Layla", "Eric Clapton", "Layla - Acoustic; Live at MTV Unplugged", &["Eric Clapton"]),
            ("Hotel California", "Eagles", "Hotel California - Live On MTV, 1994", &["Eagles"]),
            ("Hotel California", "Eagles", "Hotel California - Live; 2011 Remaster", &["Eagles"]),
            ("Blue Monday", "New Order", "Blue Monday (Instrumental)", &["New Order"]),
            ("Titanium", "David Guetta", "Titanium (Alesso Remix)", &["David Guetta"]),
            ("Heat Waves", "Glass Animals", "Heat Waves (Slowed + Reverb)", &["Glass Animals"]),
            ("", "Adele", "Hello", &["Adele"]),
            ("Hello", "", "Hello", &["Adele"]),
        ] {
            assert_eq!(chosen(title, artist, &[song(theirs, by, "Album")]), "", "{title} by {artist} against {theirs} by {by:?}");
        }
    }

    #[test]
    fn a_remix_on_the_radio_is_that_remix_and_a_name_with_live_in_it_is_a_name() {
        let found = [song("Titanium (feat. Sia)", &["David Guetta", "Sia"], "Nothing but the Beat"), song("Titanium (feat. Sia) - Alesso Remix", &["David Guetta", "Sia", "Alesso"], "Titanium")];
        assert_eq!(chosen("Titanium (Alesso Remix)", "David Guetta", &found), "Titanium (feat. Sia) - Alesso Remix / Titanium");
        assert_eq!(chosen("Titanium", "David Guetta", &found), "Titanium (feat. Sia) / Nothing but the Beat");
        assert_eq!(chosen("Live and Let Die", "Wings", &[song("Live And Let Die - 2018 Remaster", &["Wings"], "Wings Greatest")]), "Live And Let Die - 2018 Remaster / Wings Greatest");
        assert_eq!(chosen("Violet", "Hole", &[song("Violet", &["Hole"], "Live Through This")]), "Violet / Live Through This");
        assert_eq!(chosen("(I Can't Get No) Satisfaction", "The Rolling Stones", &[song("(I Can't Get No) Satisfaction - Mono Version", &["The Rolling Stones"], "Out Of Our Heads")]), "(I Can't Get No) Satisfaction - Mono Version / Out Of Our Heads");
        assert_eq!(chosen("Danger Zone", "Kenny Loggins", &[song("Danger Zone - From \"Top Gun\" Original Soundtrack", &["Kenny Loggins"], "Top Gun")]), "Danger Zone - From \"Top Gun\" Original Soundtrack / Top Gun");
    }

    #[test]
    fn spotify_is_asked_by_field_first_and_then_in_plain_words() {
        assert_eq!(questions("Praise the Lord (Da Shine) [feat. Skepta]", "A$AP Rocky ft. Skepta"), ["track:Praise the Lord Da Shine artist:A$AP Rocky", "Praise the Lord Da Shine A$AP Rocky"]);
        assert_eq!(questions("Re: \"Stacks\"", "Bon Iver")[1], "Re Stacks Bon Iver");
    }

    #[test]
    fn the_answer_is_read_without_what_cannot_be_played() {
        let track = |uri: &str, playable: Option<bool>| json!({"uri": uri, "name": "A", "is_playable": playable, "artists": [{"name": "B"}, {"name": "C"}], "album": {"name": "D", "album_type": "compilation"}});
        let answer = json!({"tracks": {"items": [track("spotify:track:1", None), track("spotify:track:2", Some(false)), track("spotify:local:x", None), null]}});
        assert_eq!(read(&answer), [Found { uri: "spotify:track:1".into(), title: "A".into(), artists: vec!["B".into(), "C".into()], album: "D".into(), collection: true }]);
        assert!(read(&Value::Null).is_empty());
    }
}
