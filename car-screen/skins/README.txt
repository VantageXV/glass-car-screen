SKINS FOR THE CAR SCREEN

Each folder in here is a skin. Pick one on the car screen: Settings > Skins.
Default is built into the program. It is always there and can't be changed.


MAKE YOUR OWN

1. Copy the Example folder in here and give the copy a new name, such as "My skin".
   (Don't edit the skins that came with the program: a new version puts its own back.)
2. Put your pictures in your folder.
3. Open skin.json with Notepad and name them there. Save.
4. On the car screen: Settings > Skins > Refresh. Your changes show at once, also while the game runs, and what
   plays plays on. Then pick your skin.

If something is wrong, the Skins page says what and in which line. The rest of the skin still works.

To share a skin, share its folder. To add one from someone else, put its folder in here. A skin is
pictures, colours and styles. It can also bring pages (see below), which are boxed in: they can't read your files or
logins, or reach the internet.


SKIN.JSON

Everything is optional. What you leave out looks as in Default. Lines that start with // are notes.
Mind the commas: one after every line but the last one inside { }.
Pictures can be .png, .jpg, .webp, .gif or .svg, up to 20 MB, and can be in folders: "icons/fuel.svg".
Colours are written as "#2f8bff", or "#2f8bff80" for one that is half see-through.

name, author         What the Skins page shows.
background           A picture ("background.jpg"; 1920 x 1080 is plenty), one colour, or a list of 2 to 6 colours from
                     top to bottom: ["#0a2a55", "#030812"]. Settings > Screen can switch back to the other backgrounds.
corners              How round the panels are, 0 (square) to 4. Default 1.8.
font                 A font file: "font.ttf" (.ttf, .otf, .woff, .woff2).
cover                The picture for songs without one of their own.
clusterBackground    A picture behind our dash cluster. It is stretched to the cluster's shape, about 3 to 1.

colors
  text, dim          Letters, and the quieter ones.
  buttons            Pressed buttons and other bright parts; buttonText is what is written on them.
  panel, bars        The glass panels; the sidebar and the keyboard.
  lines              Thin lines, quiet buttons and the marks on the dials.
  good, warning      Green and amber things, such as lights that are on, or low fuel.
  bad, info          Red and blue things, such as damage and the needles, or high beam.


DIALS (SPEEDOMETER AND REVS)

Write what is for both in "dials", and what is for only one in "speed" or "rpm".
Measures are in hundredths of the dial's width: 50 is the middle, 0 and 100 the edges.

face                 Your picture of the dial. Square, for instance 800 x 800, see-through around the circle.
needlePicture        Your needle. The same square, with the needle pointing straight up and turning round the middle.
hub                  A picture on top of the needle, such as a cap. It doesn't turn.
needle               Without a picture: "line", "long", "short", "wedge" or "none".
start, sweep         Where 0 is, in degrees from the top (-125 is lower left), and how far round the dial goes (250).
max, step            The highest number and the steps between. Speed: { "mph": 160, "kmh": 260, "kn": 140 }.
                     Revs are in thousands: 8. If your face has numbers printed on it, set these to match it.
red                  Revs: where the red starts, in thousands, or false for none.
ticks, numbers       true or false: our marks and numbers. Turn them off if your face has its own.
numberRadius, numberSize     How far out our numbers are (30), and how large (7.5).
value, unit          true or false: the number in the middle, and mph or rpm below it.
valueY, valueSize, unitY     Where they are (78 and 88, from the top), and how large (17).
glow                 A colour for a light behind the needle that follows it round. glowWidth is how wide it is (26).
bar                  A colour for a bar that fills up to the needle. barWidth (4) and barRadius (46).
color, valueColor    Marks and numbers; the number in the middle.
faceColor, rimColor, needleColor, redColor, hubColor     For dials without a picture.


ICONS

"icons": { "fuel": "fuel.svg" }
An .svg takes the colour that the car screen gives it, so one shape is enough: it turns amber when the fuel is low.
A .png or other picture keeps its own colours and doesn't change.
Icons are square. These are the names:

  Car        fuel engine car wrench tyre door brake pedal wheel park shifter gauge heat road
  Lights     left right low high head bulb hazard
  Controls   lock unlock ajar window mirror bonnet boot roof siren
  Buttons    home grid layers globe bag radio gear play pause next prev power vol sun clock
             plus minus x up down swap dash wide shrink big grip next1 note brush
  Maps       map north target flag pin edit bin go

"apps": { "youtube": "youtube.png" }
Pictures for apps, by the app's name on the car screen in small letters: "youtube", "spotify", "browser", "radio",
"telemetry", or the name of a site you added.


PAGES, FOR A REDESIGN

"pages": { "home": "home.html", "telemetry": "telemetry.html", "cluster": "cluster.html" }
Pages of your own in place of the home screen, Telemetry and our dash cluster. Name only those that you have.
"Example redesign" has all three, and docs\For developers.md in the car-screen folder says how they are written.
Settings > Skins > Its own pages turns them off and leaves the skin's colours.


SKIN.CSS, FOR THOSE WHO KNOW CSS

A file skin.css in your folder is added after everything else, so it can change anything on the car screen.
It can only use files in your folder: url(picture.png). Keep it still: every change on the screen costs the game
time, so leave out animations, blur and transitions.

The map's colours are variables, with these for the dark map: :root { --map: #18222d; --map-edge: #101820;
--map-road: #3a4a5b; --map-wide: #66798d; --map-dirt: #4b4639; --map-way: #4c9dff; --map-way-edge: #1c4f94;
--map-me: #4c9dff; --map-text: #c3d0dc; --map-halo: #101820; --map-house: #293949; --map-house-edge: #394c5e }. Buildings you
can go into are --map-inside and --map-inside-edge; left out, they follow the colour of your buttons. The light map has its own, which begin with --day-map
(--day-map-road and so on). Houses that you own, from apps and mods, are --map-mine. --map-turn is the sign with the next turn. --map-limit and --map-limit-ink are the speed limit sign, --map-limit-over and --map-limit-over-ink the same while you are too fast. --ring is the fuel ring on the dash cluster, --ring-low its colour while the fuel is low.
The player's colour comes from the picture of what plays (--art and --art2 on #np). To leave it as plain glass:
#np.mood::before { display: none }
The radio's on demand episodes: #eps (the list), #eps .li (one of them; [aria-current=true] is the one that plays),
.ep (its picture), #shelf (the shows).
Tall screens: #s has the class "tall" on them, "split" with two halves (and "up" while the other half is on top), and
"line" with one app and the player as a line. #s2 is the other half, #split the line between them, #snap its buttons.
