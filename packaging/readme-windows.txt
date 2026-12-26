GRUBCRAFT for Windows
=====================

Starting the game
-----------------
1. Unzip the whole folder first. Do not run the game from inside the zip.
2. Open the Grubcraft folder and double-click grubcraft.exe.
Keep the files in the Grubcraft folder together: grubcraft.exe holds the
game, dxcompiler.dll and dxil.dll help it start fast, and the art folder
holds the models and textures. Nothing needs installing. You can move the
folder anywhere. The game is big (1.2 GB): the first start can take half a
minute while Windows Defender scans it.
If it runs slowly, choose Balanced or Battery under Settings, Graphics.

"Windows protected your PC" (SmartScreen)
-----------------------------------------
Grubcraft is not signed by a big publisher, so Windows warns you the
first time. This is normal.
1. Click "More info".
2. Click "Run anyway".
Windows remembers your choice.

If instead Windows says "Smart App Control blocked an app", there is no
"Run anyway": Smart App Control blocks every app that is not signed by a
known publisher. Turn it off in Windows Security > App & browser control >
Smart App Control settings.

Allow Grubcraft through the firewall
------------------------------------
LAN games need this, or friends cannot find or join your game.
When Windows asks "Allow Grubcraft to communicate on these networks?":
1. Tick "Private networks".
2. Click "Allow access".
If you missed the question:
1. Open Start and type "Allow an app through Windows Firewall".
2. Click "Change settings", then find grubcraft (or "Grubcraft").
3. Tick "Private" for it, then click OK.
Your Wi-Fi must be set to a Private network. In Settings, open Network &
internet, open your Wi-Fi, and choose "Private network".

Hosting a game
--------------
1. In the main menu, click Play.
2. Under "Host a game", click Host.
3. The lobby shows your join code (like K7QD-M2XA) and your address.
   With Tailscale running it also shows a Tailscale code for friends
   who are not on your Wi-Fi.
   Friends on the same network will also see your game in their list.
4. When everyone is in, click Start.

Joining a game
--------------
1. In the main menu, click Play.
2. Under "Join a game", click your friend's game in the list.
   If it is not there, type their join code or address in the box.
3. Click Join.

Everyone must run the same version of Grubcraft. If the lobby says the
versions differ, get the same zip from the same person, or update from the
main menu (below) to bring everyone to the newest version.

Playing over the internet: everyone installs Tailscale (tailscale.com)
and signs in. The host shares their computer with the others from the
Tailscale admin page (Share). Friends then type the lobby's Tailscale code
(or the host's address starting with 100.) into Join. The game list only
finds games on the same Wi-Fi.

Updating
--------
Grubcraft can update itself. Keep the Grubcraft folder somewhere you can
write to, such as your Desktop, Documents or a games folder (not Program
Files). When a newer version is out, a line appears under the buttons in the
main menu. Click Update, wait for it to download, then click Restart now.
The game starts again on the new version. An update fetches only the art
that has changed, and goes on where it stopped if the connection breaks. If
the main menu says that art files are missing, click Fetch them.
If the update fails, the line says why; Try again tries once more.
To stop the game checking, set check_for_updates to false in settings.ron.

If the game crashes or won't start
----------------------------------
A message box says what went wrong and where the log is. Grubcraft
keeps a log and writes a crash report. Send the newest files from these
folders to whoever gave you the game:
  %APPDATA%\Grubcraft (paste that into the Explorer address bar)
    crashes   (one text file per crash)
    logs      (grubcraft.log is the latest run)
