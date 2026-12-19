# Prism Run  •  Rooftop Sprint

In Nova, choose **Projects → Prism Run → Rooftop Sprint** and press **F5**. If you are opening the project on another PC, copy this folder into the Projects folder beside Nova.exe before launching the editor.

## Beat the course

Walk diagonally left toward the first gold prism with **W + A**. The timer starts when you collect it. Watch for the next gold prism on your right, hold **W + D** and jump with **Space** a little before the red bar. Cross back to the left for the third prism. Finish in the green arch.

Touching a laser or falling off the roof sends you to the last checkpoint. The clock keeps running. Press **R** for another attempt, **P** to pause and **Esc** to exit play. Gold takes under eight seconds and silver takes under fourteen.

## Edit a rule

- Open **Script**. Change speed from 1.8 to 1.0 to slow the sweep of both bars. Change gold or silver to set new time limits.
- Click **Check**, then play. You can use **Edit script → Apply and resume** during play. Reloading resets the timer and rebuilds the route while leaving the player in place.
- Move a pad such as **Sky pad** in the 3D scene. The corresponding prism moves to that pad at startup. Keep its name intact because the script uses it to find the pad.
- The **Laser A** and **Laser B** groups move from the script. Change the values of a and b to move their paths. The collision check uses the same numbers.
- The towers are separate groups under **Prism City**. Edit their colors or move them to change the skyline.
- Save under a new scene name to keep the original course. Use **Export game** to make a standalone Windows game. You can find it under **File → Show exports folder**.

The scene and script files in this folder can be copied together. The game needs no downloads.
