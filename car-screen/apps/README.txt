APPS FOR THE CAR SCREEN

Each folder in here is an app. To add one from someone else, put its folder in here: it shows within two seconds, also
while the game runs. To remove it, delete its folder. Settings > Apps and mods on the car screen lists them all, turns
each one on or off, and says what an app may do and what is wrong with one that doesn't work.

The Examples are off until you turn them on there:
  Trip              A page with how far, how fast and how much fuel.
  Map places        Places, a house of your own and an area on the map, from a text file.
  Speed warning     A function that works by itself, with a panel of settings.
  Garage            The page of an example mod (docs\mods).

An app is boxed in: it can't read your files, logins or other apps. If one wants the internet, or to control the car,
the car screen asks you once.

MAKE YOUR OWN: docs\For developers.md. The shortest one is a folder with this app.json, which puts a house on the map:

{
  "name": "My house",
  "icon": "home",
  "map": [ { "x": -312, "y": 1204, "name": "My house", "owned": true } ]
}

To try apps without the game, open "Try apps without the game.cmd" in the car-screen folder.
Copy an example before you change it, and give the copy another "id": a new version puts its own examples back.
