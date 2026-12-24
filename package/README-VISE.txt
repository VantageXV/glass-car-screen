GLASS CAR SCREEN 0.30.0, FOR VISE
A working screen for the dashboards of four cars. A beta, by VantageXV. Free software, GPL-3.0-or-later.

This download is for any Windows build that VISE works with. For LarpMoreBetter there is also a download that needs no
VISE. Use one of the two, not both.

YOU NEED
- the game, version 1.0.2.1, and a build that runs it on Windows 10 or 11
- VISE for Windows, 0.9.10 or newer: https://github.com/letilav0/VISE/releases

INSTALL (with the game closed)
1. Put VISE in the folder that holds your build's own .exe, as its page says. xinput1_4.dll and vise_core.dll are then
   beside that .exe.
2. Put the "plugins" and "car-screen" folders of this download in the same folder. If Windows asks about merging
   "plugins", say yes. No file of the game, your build or VISE is replaced.
3. Start the game as you always do.

  the folder with your build's .exe
    xinput1_4.dll, vise_core.dll          (VISE)
    plugins\car_screen.asi, car_screen.txt
    car-screen\car-screen.exe and more

USE
Get in a Benefactor Dubsta, Obey Animus, Benefactor Schafter S or Enus Paragon and start the engine.
- F2, or LB + RB on a controller: the camera goes to the screen, and back
- the same, held for most of a second: the screen off or on
- Mouse: pointer, left button selects, right button goes back, wheel scrolls
- Keys: arrows, Enter, Backspace (back), Home, P (play), Page Up / Page Down (previous / next), Tab (switch apps)
- Controller: D-pad, A selects, B back, Y home, X play, LB / RB previous / next, View switches apps, right stick scrolls,
  or moves a pointer after you press it
To sign in to YouTube, Spotify and others with your own mouse and keyboard, open "Open car screen" in the car-screen
folder before you start the game. Everything else is in car-screen\README.txt.

F2 OR LB + RB DOES TWO THINGS?
VISE's mouse and keyboard plugin (vise-mnk) uses F2 as well, and its mods menu can use LB + RB. Change ours in
plugins\car_screen.txt: take away the # before "toggle" and write another key, such as  toggle = F6, PAD_LB+PAD_RB
Or change VISE's in plugins\vise-mnk.ini.

IT DOESN'T SHOW?
- vise.log, beside the .exe, should say: loaded plain ASI 'car_screen.asi'
  If there is no vise.log, VISE itself isn't loaded: see VISE's page.
- plugins\car_screen.log says what the add-on did, and why not if it didn't.
- The screen stays black until the engine runs, and only those four cars have one.
Before you post a log, look through it: folder names in it can hold your Windows user name.

UPDATE: copy the new files over the old ones. Your settings, logins and own skins stay.
REMOVE: delete car_screen.asi, car_screen.txt, car_screen.log and car-screen.json in plugins, and the car-screen folder.
Your logins and settings are in
%LOCALAPPDATA%\Glass car screen: delete that too if you want. Never share that folder.
