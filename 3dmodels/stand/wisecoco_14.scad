// Wisecoco 14" Stretched Bar Monitor (354 x 124 x 13 mm, VESA 75x75)
// Quick-Detach Dovetail Rail Desk Stand (inspired by MakerWorld #1324411)
// Designed for support-free printing on Prusa i3 MK3S+ (250 x 210 mm bed)

$fn = 64;
eps = 0.01;

// ---------- [Build Selector] ----------
// "assembly" : Stand + plate + translucent monitor & speaker zones
// "plate"    : VESA 75 plate flat on Z=0 (support-free)
// "stand"    : Stand upright on Z=0 (support-free)
// "both"     : Side-by-side on single 250x210 mm bed (240 x 146 mm)
part = "assembly"; // [assembly, plate, stand, both]

// ---------- [Monitor Parameters] ----------
mon_w          = 354.0;
mon_h          = 124.0;
mon_t          = 13.0;   // Housing depth
vesa_pitch     = 75.0;   // 75x75 mm VESA pattern
// Estimated rear speaker vent locations from image (relative to center)
spk_left_cx    = -64.6;
spk_right_cx   =  65.7;
spk_w          =  19.4;
spk_h          =   8.6;
spk_z_center   =  43.2;  // Above vertical center (14.5~23.2 mm from top)

// ---------- [Stand & Ergonomics] ----------
tilt_deg       = 15.0;   // Backward tilt from vertical (same as #1324411)
desk_clearance = 20.0;   // Gap under monitor rear-bottom corner to desk
base_w         = 146.0;
base_front_y   = -58.0;  // Forward extent from VESA X-Z reference axis
base_rear_y    =  78.0;  // Rearward extent (extra leverage for touch/press)
base_t         =   6.0;
base_corner_r  =  12.0;

// Silicone rubber foot pockets (under base)
enable_feet    = true;
foot_d         =  10.4;
foot_depth     =   1.0;
foot_inset     =  14.0;

// ---------- [VESA Plate & M4 Holes] ----------
plate_w        =  96.0;  // ±48 mm clears speakers (±55 mm inner edge) by ~7 mm/side
plate_h        =  96.0;
plate_t        =   7.0;  // 3.4 mm clamping web left under counterbore
plate_r        =   6.0;
m4_hole_d      =   4.4;
m4_cb_d        =   8.4;  // Fits M4 socket cap / pan head
m4_cb_depth    =   3.6;

// ---------- [Quick-Detach Dovetail Rail] ----------
rail_w_neck    =  38.0;  // Width at plate surface (clear of M4 counterbores at ±33.3)
rail_w_tip     =  50.0;  // Wider tip -> 45 deg overhang (support-free)
rail_depth     =   6.0;
rail_z_bot     = -48.0;  // Flush with bottom edge of plate
rail_z_top     =  36.0;  // 84 mm rail length

fit_tol_x      =   0.45; // Horizontal clearance per side (~0.32 mm normal to 45 deg wall)
back_gap       =   0.8;  // Keeps plate back flush against cradle front face
cradle_back_t  =   6.2;  // Back wall behind pocket
cradle_side_w  =   8.0;  // Side wall outside widest pocket edge
stop_shelf_t   =   8.0;  // Solid bottom stop under female pocket
rib_t          =   7.0;  // Twin outer rear gusset ribs (54+ mm open cable tunnel)
entry_flare_h  =   3.5;  // Top lead-in chamfer height inside female pocket
entry_flare_x  =   1.2;  // Extra side width at very top entry

// ---------- [Derived Geometry] ----------
vesa_center_z  = desk_clearance + (mon_h / 2) * cos(tilt_deg);
dovetail_slope = (rail_w_tip - rail_w_neck) / (2 * rail_depth);

y_cradle_front = plate_t;
y_pocket_back  = plate_t + rail_depth + back_gap;
y_cradle_back  = y_pocket_back + cradle_back_t;

f_w_front      = rail_w_neck + 2 * fit_tol_x;
f_w_back       = rail_w_tip  + 2 * dovetail_slope * back_gap + 2 * fit_tol_x;
cradle_w       = f_w_back + 2 * cradle_side_w;

cradle_z_bot   = rail_z_bot - stop_shelf_t;
cradle_z_top   = rail_z_top - 2.0; // 82 mm engagement

base_d         = base_rear_y - base_front_y;
base_center_y  = (base_front_y + base_rear_y) / 2;

// ---------- [2D Helpers] ----------
module rounded_rect_2d(w, h, r) {
    offset(r = r)
        square([w - 2 * r, h - 2 * r], center = true);
}

module dovetail_2d(w_front, w_back, y_front, y_back) {
    polygon([
        [-w_front / 2, y_front],
        [ w_front / 2, y_front],
        [ w_back  / 2, y_back],
        [-w_back  / 2, y_back]
    ]);
}

// ---------- [Part 1: VESA 75 Plate (local assembly frame)] ----------
// Local coords: X = left/right, Y = backward from monitor rear, Z = up along monitor
module plate_local() {
    difference() {
        union() {
            // Flat plate body: Y in [0, plate_t]
            rotate([-90, 0, 0])
                linear_extrude(height = plate_t)
                    rounded_rect_2d(plate_w, plate_h, plate_r);

            // Male dovetail rail: Y in [plate_t, plate_t + rail_depth]
            translate([0, 0, rail_z_bot])
                linear_extrude(height = rail_z_top - rail_z_bot)
                    dovetail_2d(rail_w_neck, rail_w_tip, plate_t - eps, plate_t + rail_depth);
        }

        // 4 x VESA 75x75 M4 holes with rear counterbores
        for (sx = [-vesa_pitch / 2, vesa_pitch / 2]) {
            for (sz = [-vesa_pitch / 2, vesa_pitch / 2]) {
                translate([sx, 0, sz]) rotate([-90, 0, 0]) {
                    translate([0, 0, -eps])
                        cylinder(d = m4_hole_d, h = plate_t + 2 * eps);
                    translate([0, 0, plate_t - m4_cb_depth])
                        cylinder(d = m4_cb_d, h = m4_cb_depth + eps);
                }
            }
        }
    }
}

// ---------- [Part 2: Stand Base & Cradle] ----------
module female_pocket_cut_local() {
    // Main sliding channel from rail_z_bot (stop shelf) past top opening
    translate([0, 0, rail_z_bot])
        linear_extrude(height = (cradle_z_top - rail_z_bot) + 2.0)
            dovetail_2d(f_w_front, f_w_back, y_cradle_front - eps, y_pocket_back);

    // Top lead-in entry flare for smooth blind drop-in
    hull() {
        translate([0, 0, cradle_z_top - entry_flare_h])
            linear_extrude(height = eps)
                dovetail_2d(f_w_front, f_w_back, y_cradle_front - eps, y_pocket_back);
        translate([0, 0, cradle_z_top + eps])
            linear_extrude(height = eps)
                dovetail_2d(
                    f_w_front + 2 * entry_flare_x,
                    f_w_back  + 2 * entry_flare_x,
                    y_cradle_front - eps,
                    y_pocket_back + 0.5
                );
    }
}

module stand_body() {
    // Desk base plate
    translate([0, base_center_y, 0])
        linear_extrude(height = base_t)
            rounded_rect_2d(base_w, base_d, base_corner_r);

    // Angled cradle block
    translate([0, 0, vesa_center_z])
        rotate([-tilt_deg, 0, 0])
            translate([-cradle_w / 2, y_cradle_front, cradle_z_bot])
                cube([cradle_w, y_cradle_back - y_cradle_front, cradle_z_top - cradle_z_bot]);

    // Stem connecting bottom of cradle cleanly to base plate (clears monitor rear corner)
    stem_y_front = cradle_z_bot * sin(tilt_deg) + y_cradle_front * cos(tilt_deg);
    stem_y_back  = 18.0;
    hull() {
        translate([0, 0, vesa_center_z])
            rotate([-tilt_deg, 0, 0])
                translate([-cradle_w / 2, y_cradle_front, cradle_z_bot])
                    cube([cradle_w, y_cradle_back - y_cradle_front, 2.0]);
        translate([-cradle_w / 2, stem_y_front, 0])
            cube([cradle_w, stem_y_back - stem_y_front, base_t]);
    }

    // Twin outer rear gusset ribs (leaves open center tunnel for cables)
    for (sx = [-1, 1]) {
        rx = (sx < 0) ? (-cradle_w / 2) : (cradle_w / 2 - rib_t);
        hull() {
            translate([0, 0, vesa_center_z])
                rotate([-tilt_deg, 0, 0])
                    translate([rx, y_cradle_back - 3.0, cradle_z_bot])
                        cube([rib_t, 3.0, (cradle_z_top - 2.0) - cradle_z_bot]);
            translate([rx, 4.0, 0])
                cube([rib_t, (base_rear_y - 6.0) - 4.0, base_t]);
        }
    }
}

module stand() {
    difference() {
        stand_body();

        // Subtract female dovetail pocket cleanly in tilted frame
        translate([0, 0, vesa_center_z])
            rotate([-tilt_deg, 0, 0])
                female_pocket_cut_local();

        // Optional recessed pockets for adhesive silicone feet
        if (enable_feet) {
            for (fx = [-base_w / 2 + foot_inset, base_w / 2 - foot_inset]) {
                for (fy = [base_front_y + foot_inset, base_rear_y - foot_inset]) {
                    translate([fx, fy, -eps])
                        cylinder(d = foot_d, h = foot_depth + eps);
                }
            }
        }
    }
}

// ---------- [Reference Monitor Ghost for Preview] ----------
module monitor_ghost() {
    translate([0, 0, vesa_center_z])
        rotate([-tilt_deg, 0, 0]) {
            // Body
            color([0.15, 0.18, 0.22, 0.22])
                translate([-mon_w / 2, -mon_t, -mon_h / 2])
                    cube([mon_w, mon_t, mon_h]);
            // Rear speaker vents (red markers)
            color([0.9, 0.2, 0.2, 0.6]) {
                translate([spk_left_cx  - spk_w / 2, -0.5, spk_z_center - spk_h / 2])
                    cube([spk_w, 1.5, spk_h]);
                translate([spk_right_cx - spk_w / 2, -0.5, spk_z_center - spk_h / 2])
                    cube([spk_w, 1.5, spk_h]);
            }
        }
}

// ---------- [Output Routing] ----------
if (part == "assembly") {
    stand();
    color([0.2, 0.55, 0.85])
        translate([0, 0, vesa_center_z])
            rotate([-tilt_deg, 0, 0])
                plate_local();
    monitor_ghost();
} else if (part == "plate") {
    // Rotate flat on bed: monitor side at Z=0, dovetail pointing UP (+Z)
    rotate([90, 0, 0])
        plate_local();
} else if (part == "stand") {
    stand();
} else if (part == "both") {
    // Fits on a single 250 x 210 mm Prusa i3 MK3S+ bed (240 x 146 mm total)
    translate([-52, 0, 0])
        rotate([0, 0, 90])
            translate([0, -base_center_y, 0])
                stand();
    translate([72, 0, 0])
        rotate([90, 0, 0])
            plate_local();
}

echo(str("vesa_center_z = ", vesa_center_z, " mm"));
echo(str("cradle_w      = ", cradle_w, " mm"));
echo(str("plate_w       = ", plate_w, " mm (speaker inner edge ~ ±55 mm)"));
echo(str("base_footprint= ", base_w, " x ", base_d, " mm"));