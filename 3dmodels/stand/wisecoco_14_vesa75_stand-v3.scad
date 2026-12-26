// Wisecoco 14" Stretched Bar Monitor (354 x 124 x 13 mm, VESA 75x75)
// Quick-Detach Dovetail Rail Desk Stand (inspired by MakerWorld #1324411)
// Designed for support-free printing on Prusa i3 MK3S+ (250 x 210 mm bed)
// Rev v3: Narrowed H-frame base (92 x 116 mm), lower CoG, faster print (~55% less volume), 20 x 2 mm feet

$fn = 64;
eps = 0.01;

// ---------- [Build Selector] ----------
// "assembly" : Stand + plate + translucent monitor, speakers & 20x2 mm feet
// "plate"    : VESA 75 plate flat on Z=0 (support-free)
// "stand"    : Stand upright on Z=0 (support-free)
// "both"     : Side-by-side centered on Prusa MK3S+ bed (194 x 116 mm total)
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
desk_clearance =  8.0;   // Gap under monitor rear-bottom corner to base bottom (9 mm to desk w/ feet)
base_w         = 92.0;   // Minimized width matching v2 worst-case tipping angle (~29.4 deg)
base_front_y   = -50.0;  // Forward extent from VESA X-Z reference axis
base_rear_y    =  66.0;  // Rearward extent (total depth 116 mm)
base_t         =   5.0;  // 4.0 mm solid wall remains above 1.0 mm foot pocket

// Compact H-frame skeletonized base (saves ~73% base plastic vs solid v2)
pad_d          =  28.0;  // Circular pad around each 20.6 mm pocket (3.7 mm uniform rim)
runner_w       =  24.0;  // Side runner width linking front & rear pads (encloses rear ribs)
bridge_y0      = -10.0;  // Central cross-bridge front edge (2.85 mm in front of stem)
bridge_y1      =  18.0;  // Central cross-bridge rear edge (open rear cable bay past Y=18)
base_fillet_r  =   3.0;  // Smooth concave inside corner fillet

// Silicone rubber foot pockets (under base) - 20 x 2 mm feet
enable_feet    = true;
foot_spec_d    =  20.0;  // Actual rubber foot diameter (for preview/echo)
foot_spec_h    =   2.0;  // Actual rubber foot thickness (for preview/echo)
foot_d         =  20.6;  // Pocket diameter: +0.6 mm clearance (0.3 mm/side for elephant's foot)
foot_depth     =   1.0;  // Recessed depth: 1.0 mm protruding, 4.0 mm solid base remaining above
foot_inset     =  14.0;  // Distance from outer edges to foot center (matches pad_d / 2)

// ---------- [VESA Plate & M4 Holes] ----------
plate_w        =  92.0;  // +-46 mm clears speakers (+-55 mm inner edge) by ~9 mm/side
plate_h        =  92.0;
plate_t        =   6.0;  // 3.0 mm clamping web under counterbore
plate_r        =   8.0;  // 3.09 mm corner wall outside M4 counterbore
m4_hole_d      =   4.4;
m4_cb_d        =   8.4;  // Flush for M4 pan/button head; socket cap protrudes ~1 mm in open air
m4_cb_depth    =   3.0;

// Weight/time-saving vertical through-slots in plate wings (clear of cradle & M4 holes)
enable_plate_slots = true;
slot_w         =  14.0;
slot_h         =  48.0;
slot_x         =  33.5;  // X span [26.5, 40.5]: clears cradle (+-26.25) & outer edge (+-46.0)
slot_r         =   5.0;

// ---------- [Quick-Detach Dovetail Rail (Slimmed for 520 g Monitor)] ----------
rail_w_neck    =  28.0;  // Width at plate surface
rail_w_tip     =  38.0;  // Wider tip -> 45 deg slope (support-free)
rail_depth     =   5.0;
rail_z_bot     = -44.0;  // 2 mm above plate bottom edge
rail_z_top     =  26.0;  // 70 mm rail length

fit_tol_x      =   0.45; // Horizontal clearance per side (~0.32 mm normal to 45 deg wall)
back_gap       =   0.8;  // Keeps plate back flush against cradle front face
cradle_back_t  =   5.0;  // Back wall behind pocket
cradle_side_w  =   6.0;  // Side wall outside widest pocket edge
stop_shelf_t   =   6.0;  // Solid bottom stop under female pocket
rib_t          =   5.5;  // Twin outer rear gusset ribs (41.5 mm open center cable tunnel)
rib_top_drop   =   8.0;  // Lowers rib apex slightly for faster print (still 68 mm up cradle)
rib_rear_y     =  56.0;  // Lands squarely on rear circular rubber foot pads
entry_flare_h  =   3.0;  // Top lead-in chamfer height inside female pocket
entry_flare_x  =   1.0;  // Extra side width at very top entry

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
cradle_z_top   = rail_z_top - 2.0; // 68 mm engagement

base_d         = base_rear_y - base_front_y;
foot_cx        = base_w / 2 - foot_inset;
foot_cy_f      = base_front_y + foot_inset;
foot_cy_r      = base_rear_y  - foot_inset;
foot_coords    = [
    [-foot_cx, foot_cy_f],
    [ foot_cx, foot_cy_f],
    [-foot_cx, foot_cy_r],
    [ foot_cx, foot_cy_r]
];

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

module h_frame_base_2d() {
    // Morphological closing rounds concave junctions cleanly without expanding outer bounds
    offset(r = -base_fillet_r)
        offset(r = base_fillet_r)
            union() {
                // 4 circular rubber foot pads
                for (p = foot_coords)
                    translate(p)
                        circle(d = pad_d);

                // Left & right longitudinal runners directly under rear ribs
                for (sx = [-1, 1])
                    translate([sx * foot_cx - runner_w / 2, foot_cy_f])
                        square([runner_w, foot_cy_r - foot_cy_f]);

                // Central cross-bridge directly under angled stem
                translate([-foot_cx, bridge_y0])
                    square([2 * foot_cx, bridge_y1 - bridge_y0]);
            }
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

        // Wing lightening slots (support-free straight-through cutouts)
        if (enable_plate_slots) {
            for (sx = [-1, 1]) {
                translate([sx * slot_x, -eps, 0])
                    rotate([-90, 0, 0])
                        linear_extrude(height = plate_t + 2 * eps)
                            rounded_rect_2d(slot_w, slot_h, slot_r);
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
    // Skeletonized H-frame desk base
    linear_extrude(height = base_t)
        h_frame_base_2d();

    // Angled slim cradle block
    translate([0, 0, vesa_center_z])
        rotate([-tilt_deg, 0, 0])
            translate([-cradle_w / 2, y_cradle_front, cradle_z_bot])
                cube([cradle_w, y_cradle_back - y_cradle_front, cradle_z_top - cradle_z_bot]);

    // Stem connecting bottom of cradle cleanly to central cross-bridge
    stem_y_front = cradle_z_bot * sin(tilt_deg) + y_cradle_front * cos(tilt_deg);
    stem_y_back  = bridge_y1;
    hull() {
        translate([0, 0, vesa_center_z])
            rotate([-tilt_deg, 0, 0])
                translate([-cradle_w / 2, y_cradle_front, cradle_z_bot])
                    cube([cradle_w, y_cradle_back - y_cradle_front, 2.0]);
        translate([-cradle_w / 2, stem_y_front, 0])
            cube([cradle_w, stem_y_back - stem_y_front, base_t]);
    }

    // Twin outer rear gusset ribs landing directly on side runners & rear foot pads
    for (sx = [-1, 1]) {
        rx = (sx < 0) ? (-cradle_w / 2) : (cradle_w / 2 - rib_t);
        hull() {
            translate([0, 0, vesa_center_z])
                rotate([-tilt_deg, 0, 0])
                    translate([rx, y_cradle_back - 3.0, cradle_z_bot])
                        cube([rib_t, 3.0, (cradle_z_top - rib_top_drop) - cradle_z_bot]);
            translate([rx, 4.0, 0])
                cube([rib_t, rib_rear_y - 4.0, base_t]);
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

        // Recessed pockets for adhesive 20 x 2 mm rubber feet
        if (enable_feet) {
            for (p = foot_coords) {
                translate([p[0], p[1], -eps])
                    cylinder(d = foot_d, h = foot_depth + eps);
            }
        }
    }
}

// ---------- [Reference Ghosts for Preview Only] ----------
module feet_ghost() {
    if (enable_feet) {
        color([0.12, 0.12, 0.12, 0.75]) {
            for (p = foot_coords) {
                translate([p[0], p[1], foot_depth - foot_spec_h])
                    cylinder(d = foot_spec_d, h = foot_spec_h);
            }
        }
    }
}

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
    feet_ghost();
    color([0.2, 0.55, 0.85])
        translate([0, 0, vesa_center_z])
            rotate([-tilt_deg, 0, 0])
                plate_local();
    monitor_ghost();
} else if (part == "plate") {
    // Flat on bed: monitor side at Z=0, dovetail pointing UP (+Z)
    rotate([90, 0, 0])
        plate_local();
} else if (part == "stand") {
    stand();
} else if (part == "both") {
    // Fits centered on Prusa i3 MK3S+ bed (194 x 116 mm total, 10 mm gap)
    translate([-(base_w / 2 + 5.0), -(base_front_y + base_rear_y) / 2, 0])
        stand();
    translate([ (plate_w / 2 + 5.0), 0, 0])
        rotate([90, 0, 0])
            plate_local();
}

echo(str("vesa_center_z   = ", vesa_center_z, " mm (above base bottom)"));
echo(str("desk_gap_rear   = ", desk_clearance + (foot_spec_h - foot_depth), " mm (actual desk clearance w/ feet)"));
echo(str("cradle_w        = ", cradle_w, " mm"));
echo(str("plate_size      = ", plate_w, " x ", plate_h, " x ", plate_t, " mm (speaker inner edge ~ +-55 mm)"));
echo(str("base_footprint  = ", base_w, " x ", base_d, " mm (H-frame open bay)"));
echo(str("foot_pocket     = d=", foot_d, " x ", foot_depth, " mm (protrusion ", foot_spec_h - foot_depth, " mm, base left ", base_t - foot_depth, " mm)"));
echo(str("foot_centers    = X +-", foot_cx, " mm, Y ", foot_cy_f, " / ", foot_cy_r, " mm"));
