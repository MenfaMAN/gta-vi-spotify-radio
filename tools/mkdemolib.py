"""Writes plugin/assets/demo.tsv, the library that `demo = yes` shows: real songs, albums and shows, none of
them anyone's own library. The names below are chosen here; the lengths, the albums' songs, today's chart and
the shows' newest episodes are asked of Apple's public catalogue and the shows' own feeds, so that nothing
is made up except the one show that says so.

  python mkdemolib.py

The cover pictures are not fetched here and not kept in the project: each line names where the public
catalogue shows the cover, and the plugin loads it from there when the demo is looked at. What has no
such address gets a cover the plugin draws.
"""
import json, re, time, urllib.parse, urllib.request
import xml.etree.ElementTree as ET
from email.utils import parsedate_to_datetime
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "plugin" / "assets" / "demo.tsv"
WAIT = 3.2  # the catalogue answers about twenty questions a minute
CHART = "Today's Hits"
CHART_SONGS = 14
EPISODES = 14

PLAYLISTS = {
    "Vice City Nights": [
        ("In the Air Tonight", "Phil Collins"), ("Out of Touch", "Daryl Hall & John Oates"), ("Billie Jean", "Michael Jackson"), ("Africa", "Toto"),
        ("Dance Hall Days", "Wang Chung"), ("Self Control", "Laura Branigan"), ("Everybody Wants to Rule the World", "Tears for Fears"), ("Take On Me", "a-ha"),
        ("Maneater", "Daryl Hall & John Oates"), ("Hot Together", "The Pointer Sisters"), ("Sweet Dreams (Are Made of This)", "Eurythmics"), ("Running Up That Hill (A Deal with God)", "Kate Bush"),
    ],
    "Leonida Road Trip": [
        ("Love Is a Long Road", "Tom Petty"), ("California Dreamin'", "The Mamas & The Papas"), ("Go Your Own Way", "Fleetwood Mac"), ("Free Fallin'", "Tom Petty"),
        ("Hotel California", "Eagles"), ("Born to Run", "Bruce Springsteen"), ("Radar Love", "Golden Earring"), ("Life Is a Highway", "Tom Cochrane"),
        ("Take It Easy", "Eagles"), ("Sweet Home Alabama", "Lynyrd Skynyrd"), ("Fortunate Son", "Creedence Clearwater Revival"), ("Mr. Blue Sky", "Electric Light Orchestra"),
    ],
    "Psychedelic Highway": [
        ("Flower In A Hurricane", "Justice"), ("Let It Happen", "Tame Impala"), ("The Less I Know the Better", "Tame Impala"), ("Borderline", "Tame Impala"), ("Feels Like We Only Go Backwards", "Tame Impala"),
        ("Electric Feel", "MGMT"), ("Kids", "MGMT"), ("Chamber of Reflection", "Mac DeMarco"),
        ("Instant Crush", "Daft Punk"), ("Midnight City", "M83"), ("Do I Wanna Know?", "Arctic Monkeys"), ("New Person, Same Old Mistakes", "Tame Impala"),
    ],
    CHART: [],
    "Golden Oldies": [
        ("California Dreamin'", "The Mamas & The Papas"), ("Be My Baby", "The Ronettes"), ("My Girl", "The Temptations"), ("Stand by Me", "Ben E. King"),
        ("(Sittin' On) The Dock of the Bay", "Otis Redding"), ("Good Vibrations", "The Beach Boys"), ("For What It's Worth", "Buffalo Springfield"), ("The House of the Rising Sun", "The Animals"),
        ("Happy Together", "The Turtles"), ("Monday, Monday", "The Mamas & The Papas"), ("Wouldn't It Be Nice", "The Beach Boys"), ("Paint It, Black", "The Rolling Stones"),
    ],
    "West Coast Classics": [
        ("Still D.R.E.", "Dr. Dre"), ("California Love", "2Pac"), ("Nuthin' But a \"G\" Thang", "Dr. Dre"), ("Gin and Juice", "Snoop Dogg"),
        ("Regulate", "Warren G"), ("It Was a Good Day", "Ice Cube"), ("The Next Episode", "Dr. Dre"), ("Straight Outta Compton", "N.W.A."),
        ("Drop It Like It's Hot", "Snoop Dogg"), ("m.A.A.d city", "Kendrick Lamar"), ("HUMBLE.", "Kendrick Lamar"), ("Not Like Us", "Kendrick Lamar"),
    ],
    "Night Drive": [
        ("Nightcall", "Kavinsky"), ("A Real Hero", "College & Electric Youth"), ("Blinding Lights", "The Weeknd"), ("Midnight City", "M83"),
        ("Resonance", "Home"), ("Sunset", "The Midnight"), ("Turbo Killer", "Carpenter Brut"), ("Odd Look", "Kavinsky"),
        ("Under Your Spell", "Desire"), ("Starboy", "The Weeknd"), ("After Dark", "Mr.Kitty"), ("Save Your Tears", "The Weeknd"),
    ],
    "Latin Heat": [
        ("Gasolina", "Daddy Yankee"), ("Danza Kuduro", "Don Omar"), ("Mi Gente", "J Balvin"), ("Despacito", "Luis Fonsi"),
        ("Provenza", "KAROL G"), ("La Bachata", "Manuel Turizo"), ("Vivir Mi Vida", "Marc Anthony"), ("Conga", "Miami Sound Machine"),
        ("Bailando", "Enrique Iglesias"), ("Suavemente", "Elvis Crespo"), ("Rakata", "Wisin & Yandel"), ("Hips Don't Lie", "Shakira"),
    ],
    "Rock Radio": [
        ("Back in Black", "AC/DC"), ("Sweet Child O' Mine", "Guns N' Roses"), ("Smells Like Teen Spirit", "Nirvana"), ("Don't Stop Believin'", "Journey"),
        ("Bohemian Rhapsody", "Queen"), ("Paranoid", "Black Sabbath"), ("Enter Sandman", "Metallica"), ("Livin' on a Prayer", "Bon Jovi"),
        ("Seven Nation Army", "The White Stripes"), ("Mr. Brightside", "The Killers"), ("Everlong", "Foo Fighters"), ("Radio Ga Ga", "Queen"),
    ],
    "Soul & Funk": [
        ("Superstition", "Stevie Wonder"), ("September", "Earth, Wind & Fire"), ("Got to Give It Up", "Marvin Gaye"), ("Le Freak", "Chic"),
        ("Ain't No Sunshine", "Bill Withers"), ("Lovely Day", "Bill Withers"), ("Let's Stay Together", "Al Green"), ("Get Lucky", "Daft Punk"),
        ("What's Going On", "Marvin Gaye"), ("Move On Up", "Curtis Mayfield"), ("Give Up the Funk (Tear the Roof Off the Sucker)", "Parliament"), ("Good Times", "Chic"),
    ],
}
# The album, who it is by, and how many songs it had when it came out (later editions add more).
ALBUMS = [
    ("Grand Theft Auto VI: Original Score", "Justice", 51),
    ("Currents", "Tame Impala", 13), ("If You Can Believe Your Eyes and Ears", "The Mamas & The Papas", 12), ("After Hours", "The Weeknd", 14), ("Rumours", "Fleetwood Mac", 11),
    ("Thriller", "Michael Jackson", 9), ("Random Access Memories", "Daft Punk", 13), ("DAMN.", "Kendrick Lamar", 14), ("Full Moon Fever", "Tom Petty", 12),
]
SHOWS = ["Dan Carlin's Hardcore History", "Huberman Lab", "Stuff You Should Know", "Lex Fridman Podcast", "99% Invisible", "Radiolab", "Conan O'Brien Needs A Friend", "Darknet Diaries"]
# Songs the catalogue's search does not come up with: their lengths as their records give them.
# The length, and the album whose cover is theirs.
KNOWN = {("The Less I Know the Better", "Tame Impala"): (216, "Currents")}
# In December the chart is one long Christmas record: those are left out, so that the list is of the year
# (and a title that would need bleeping on a picture).
SEASONAL = r"christmas|santa|jingle|snow|sleigh|rudolph|wonderful time|holiday|navidad|mistletoe|winter wonderland|noel|reindeer|xmas|silent night|frosty|deck the|carol|mele kalikimaka|merry|bells|grinch|chipmunk|drummer boy|december|nutcracker|underneath the tree|saint nick|stfu"
# The albums' songs, once asked: a playlist's song that is on one of them has its length from there.
FOUND = {}
# The one thing that is made up, and says so: a show whose lines the demo can put on the subtitle line.
MADE_UP = ("Ideas at Idle", "A made-up show, for the subtitles", [
    "What a Road Is For", "The Ship of Theseus, with a Wrench", "On Waiting at Red Lights", "Maps and Territories", "Why Radios Feel Like Company", "The Trolley and the Tow Truck",
    "Being Lost on Purpose", "Small Talk as Philosophy", "The Car You Used to Have", "Is a Shortcut Ever Shorter", "Borrowed Time, Borrowed Cars", "Strangers at the Pump",
])


def ask(url, raw=False):
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (demo library maker)"})
    for attempt in range(4):
        try:
            data = urllib.request.urlopen(request, timeout=40).read()
            return data if raw else json.loads(data)
        except Exception as error:  # the catalogue says "slow down" with an error: wait and ask again
            print("   ", type(error).__name__, str(error)[:80], flush=True)
            time.sleep(15 * (attempt + 1))
    return None


def catalogue(**query):
    time.sleep(WAIT)
    return (ask("https://itunes.apple.com/search?" + urllib.parse.urlencode(query)) or {}).get("results", [])


def cover(row, name="artworkUrl100"):
    """Where the catalogue shows the cover, 600 pixels a side."""
    return re.sub(r"/\d+x\d+bb\.", "/600x600bb.", row.get(name) or row.get("artworkUrl100") or "")


def left_out(title):
    """Titles the public copy must not hold (the words of publish.local.json, where there is one)."""
    words = Path(__file__).resolve().parent.parent / "publish.local.json"
    return words.is_file() and any(word.lower() in title.lower() for word in json.loads(words.read_text(encoding="utf-8"))["forbidden"])


def plain(text):
    return re.sub(r"[^a-z0-9]", "", text.lower().replace("&", "and"))


def tidy(title):
    """A song's name without what a later edition adds to it."""
    return re.sub(r"\s*[\(\[][^\)\]]*(remaster|version|edit|mono|stereo|single|deluxe|bonus)[^\)\]]*[\)\]]", "", title, flags=re.I).strip()


def song(title, artist):
    if (plain(title), plain(artist)) in FOUND:
        return FOUND[(plain(title), plain(artist))]
    found = catalogue(term=f"{artist} {title}", entity="song", limit=12, country="US")
    near = [row for row in found if plain(title)[:12] in plain(row.get("trackName", "")) and plain(artist)[:6] in plain(row.get("artistName", ""))]
    # Not a live take or a remix, when there is another.
    near.sort(key=lambda row: bool(re.search(r"live|remix|karaoke|re-record", row.get("trackName", "") + row.get("collectionName", ""), re.I)))
    if near and near[0].get("trackTimeMillis"):
        return round(near[0]["trackTimeMillis"] / 1000), cover(near[0])
    if (title, artist) not in KNOWN:
        return None
    long, on = KNOWN[(title, artist)]
    albums = [row for row in catalogue(term=f"{artist} {on}", entity="album", limit=8, country="US") if plain(row.get("collectionName", "")).startswith(plain(on))]
    return long, cover(albums[0]) if albums else ""


def album(title, artist, songs):
    found = catalogue(term=f"{artist} {title}", entity="album", limit=12, country="US")
    near = [row for row in found if plain(row.get("collectionName", "")).startswith(plain(title)) and plain(artist)[:6] in plain(row.get("artistName", ""))]
    near.sort(key=lambda row: (bool(re.search(r"deluxe|edition|live|remix|instrumental", row.get("collectionName", ""), re.I)), abs(row.get("trackCount", 0) - songs)))
    if not near or abs(near[0].get("trackCount", 0) - songs) > 6:
        # Not every album comes up when asked for by name: its songs do, and say which album they are on.
        on_it = [row for row in catalogue(term=f"{artist} {title}", entity="song", limit=25, country="US") if plain(row.get("collectionName", "")) == plain(title) and plain(artist)[:6] in plain(row.get("artistName", ""))]
        near = on_it or near
    if not near:
        return [], ""
    time.sleep(WAIT)
    rows = (ask(f"https://itunes.apple.com/lookup?id={near[0]['collectionId']}&entity=song&country=US") or {}).get("results", [])
    image = cover(near[0])
    rows = sorted((row for row in rows if row.get("wrapperType") == "track" and row.get("discNumber", 1) == 1), key=lambda row: row.get("trackNumber", 0))
    for row in rows:
        FOUND[(plain(tidy(row["trackName"])), plain(artist))] = (round(row["trackTimeMillis"] / 1000), image)
    return [(tidy(row["trackName"]), round(row["trackTimeMillis"] / 1000)) for row in rows[:songs]], image


def chart():
    for host in ["rss.marketingtools.apple.com", "rss.applemarketingtools.com"]:
        feed = ask(f"https://{host}/api/v2/us/music/most-played/100/songs.json")
        if feed:
            break
    rows = (feed or {}).get("feed", {}).get("results", [])
    lengths = {}
    for start in range(0, len(rows), 50):
        ids = ",".join(row["id"] for row in rows[start:start + 50])
        time.sleep(WAIT)
        lengths.update({str(row.get("trackId")): row.get("trackTimeMillis") for row in (ask(f"https://itunes.apple.com/lookup?id={ids}&country=US") or {}).get("results", [])})
    songs, artists = [], {}
    for row in rows:
        # A chart is half one album some weeks: two songs of anyone at most.
        if lengths.get(row["id"]) and not re.search(SEASONAL, row["name"], re.I) and not left_out(row["name"]) and artists.get(row["artistName"], 0) < 2 and len(songs) < CHART_SONGS:
            artists[row["artistName"]] = artists.get(row["artistName"], 0) + 1
            songs.append((tidy(row["name"]), row["artistName"], round(lengths[row["id"]] / 1000), cover(row)))
    return songs


def seconds(text):
    parts = [float(part) for part in (text or "").strip().split(":") if part.replace(".", "").isdigit()]
    return round(sum(part * 60 ** at for at, part in enumerate(reversed(parts)))) if parts else 0


def show(name):
    found = catalogue(term=name, entity="podcast", limit=5, country="US")
    near = [row for row in found if plain(row.get("collectionName", "")).startswith(plain(name)[:22]) and row.get("feedUrl")]
    if not near:
        return None
    data = ask(near[0]["feedUrl"], raw=True)
    if not data:
        return None
    length = "{http://www.itunes.com/dtds/podcast-1.0.dtd}duration"
    episodes = []
    for item in ET.fromstring(data).iter("item"):
        title, at = (item.findtext("title") or "").strip(), item.findtext("pubDate")
        long = seconds(item.findtext(length))
        # Not the trailers and the two-minute notices.
        if title and at and long >= 600 and not left_out(title):
            episodes.append((re.sub(r"\s+", " ", title), parsedate_to_datetime(at).strftime("%Y-%m-%d"), long))
    episodes.sort(key=lambda episode: episode[1], reverse=True)
    return near[0]["collectionName"].strip(), near[0]["artistName"].strip(), episodes[:EPISODES], cover(near[0], "artworkUrl600")


def main():
    lines, missed = [], []
    albums = [(title, artist, songs, *album(title, artist, songs)) for title, artist, songs in ALBUMS]
    row = lambda *fields: lines.append("\t".join(str(field).replace("\t", " ") for field in fields))
    PLAYLISTS[CHART] = None
    for name, songs in PLAYLISTS.items():
        row("playlist", name)
        if songs is None:
            top = chart()
            print(name, len(top), flush=True)
            if len(top) < 8:
                missed.append(f"the chart: {len(top)} songs")
            for title, artist, long, image in top:
                row("song", title, artist, long, image)
            continue
        for title, artist in songs:
            found = song(title, artist)
            print(" ", title, "-", artist, found and (found[0], found[1][-40:]), flush=True)
            if not found or not found[1]:
                missed.append(f"{title} - {artist}: {found}")
            if found:
                row("song", title, artist, *found)
    for title, artist, songs, found, image in albums:
        print(title, len(found), image[-40:], flush=True)
        if len(found) != songs or not image:
            missed.append(f"album {title}: {len(found)} of {songs} songs, cover {bool(image)}")
        row("album", title, artist, image)
        for name, long in found:
            row("song", name, artist, long, image)
    for name in SHOWS:
        found = show(name)
        print(name, found and (found[0], found[1], len(found[2]), found[3][-40:]), flush=True)
        if not found or len(found[2]) < 6 or not found[3]:
            missed.append(f"show {name}")
            continue
        row("show", found[0], found[1], found[3])
        for title, date, long in found[2]:
            row("episode", title, date, long)
    name, by, topics = MADE_UP
    row("show", name, by, "")
    for at, topic in enumerate(topics):
        number = len(topics) - at
        row("episode", f"Episode #{number:03}  {topic}", f"2026-{12 - at:02}-01", 1500 + number * 97 % 1500)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(lines)} lines in {OUT}")
    print("not found:", missed or "nothing")


main()
