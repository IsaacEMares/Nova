// Switchyard • Walk into the orange switch and press E.
fn on_start() {
    target("Cube");
    message("Walk into the orange cube");
    counter(0, 1);
    if !exists("Barrier") {
        create_object("Cube", "Barrier", 0, 1, -3);
        scale("Barrier", 9, 2, 0.45);
        color("Barrier", 0.95, 0.25, 0.12);
    }
}

// @node 61
let visits = 0;
fn on_enter() {
    visits += 1;
    if exists("Barrier") { message("Press E to open the gate"); }
}
fn on_exit() {
    if exists("Barrier") { message("Return to the switch"); }
}
fn on_interact() {
    if exists("Barrier") {
        destroy("Barrier");
        color("@self", 0.12, 1.0, 0.55);
        color("Finish", 0.12, 1.0, 0.55);
        create_object("Sparkles", "Stars", 0, 1, -6);
        sound("pickup");
        target("Finish");
        counter(1, 1);
        message("Run through the green gate");
    }
}
fn update() { rotate("@self", 0, 50 * dt(), 0); }

// @node 44
fn on_enter() {
    if !exists("Barrier") { win("Gate unlocked!"); }
}
