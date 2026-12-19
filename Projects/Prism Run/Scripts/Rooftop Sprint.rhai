// PRISM RUN • rooftop time trial
// To adjust the difficulty, change the medal times and laser speed.
let gold = 8;
let silver = 14;
let speed = 1.8;
let route = ["Sun", "Sky", "Moon", "Finish"];
let stage = 0;
let started = false;
let start_tick = 0;
let ticks = 0;
let checkpoint_x = 0.0;
let checkpoint_z = 8.0;
let last_second = -1;
let warning_until = 0;

fn on_start() {
    // Rebuild the route after a live edit, using each pad as an anchor.
    for name in ["Sun", "Sky", "Moon"] {
        let pad = name + " pad";
        position(name, x(pad), 1.08, z(pad));
        color(name, 0.54, 0.77, 1.0);
        color(pad, 0.57, 0.52, 1.0);
    }
    color("Sun", 1.0, 0.74, 0.1);
    color("Gate", 1.0, 0.52, 0.29);
    color("Finish", 1.0, 0.52, 0.29);
    message("Touch the gold prism to start");
    target(route[0]);
    counter(0, 3);
}

// The two moving red bars are low enough to clear with Space.
fn update() {
    let offset = 0.46 * sin(time() * speed);
    let a = 2.75 + offset;
    let b = -2.1 - offset;
    position("Laser A", 0, 0.38, a);
    position("Laser B", 0, 0.38, b);
    ticks += 1;

    let pz = player_z();
    let hit = abs(pz - a) < 0.32 || abs(pz - b) < 0.32;
    if player_y() < -0.9 || (hit && player_y() < 0.53) {
        teleport(checkpoint_x, 0.1, checkpoint_z);
        message("Checkpoint  /  Jump over red bars");
        sound("fall");
        warning_until = ticks + 75;
        last_second = -1;
        return;
    }

    let mark = route[stage];
    if near(mark, 1.15) {
        if !started {
            started = true;
            start_tick = ticks;
        }
        if stage == 3 {
            let seconds = (ticks - start_tick) / 60;
            let medal = "Bronze";
            if seconds < silver { medal = "Silver"; }
            if seconds < gold { medal = "Gold"; }
            let fraction = (ticks - start_tick) % 60 * 100 / 60;
            let dot = ".";
            if fraction < 10 { dot = ".0"; }
            win(medal + "   /   " + seconds + dot + fraction + " s");
            return;
        }
        checkpoint_x = x(mark);
        checkpoint_z = z(mark);
        color(mark + " pad", 0.1, 1.0, 0.68);
        position(mark, 0, -24, 0);
        stage += 1;
        counter(stage, 3);
        sound("pickup");
        target(route[stage]);
        if stage == 3 {
            color("Finish", 0.1, 1.0, 0.68);
            color("Gate", 0.1, 1.0, 0.68);
        } else {
            color(route[stage], 1.0, 0.74, 0.1);
        }
        last_second = -1;
        warning_until = 0;
    }

    if started && ticks >= warning_until {
        let seconds = (ticks - start_tick) / 60;
        if seconds != last_second {
            last_second = seconds;
            if stage < 3 {
                message(seconds + " s  /  Space to jump the red bars");
            } else {
                message(seconds + " s  /  Run to the green arch");
            }
        }
    }
}

