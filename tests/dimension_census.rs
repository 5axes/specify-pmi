//! The dimension census (joint list 2.1-2.4, the gate for moving Specify's dimension selection
//! into quiddity's planner): for each named part, every dimension the intent states, as
//! (kind, faces, reference, nominal, tolerance), compared with the census recorded before the
//! move. A dimension the move loses, or one it adds, must be listed below with its reason.
//!
//! `CENSUS_WRITE=1` records the census again (only at the commit the baseline names).

mod common;

use serde_json::{Map, Value, json};
use specify_pmi::{api, part, rules};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const PARTS: [&str; 9] = [
    "fixtures/parts/pin.step",
    "fixtures/spindle.step",
    "fixtures/parts/GRM-02_shaft.step",
    "corpus:gramel/GRM-05_depth_lock_bolt.step",
    "fixtures/parts/plate.step",
    "fixtures/parts/general_locations_plate.step",
    "corpus:nist/nist_ctc_02_asme1_rc.stp",
    "corpus:nist/nist_ctc_04_asme1_rd.stp",
    "corpus:nist/nist_ctc_05_asme1_rd.stp",
];

// Why a census entry changed when general.rs's selection gave way to quiddity's plan (2.1-2.4).
const ORIGIN: &str = "the axis origin is quiddity's (a datum plane on the axis, else its minimum \
    bound), not general.rs's lowest level along the first plane's normal: the same planes are \
    located from the other end";
const CURVED_END: &str = "quiddity's origin on this axis is the curved end (an end: \
    support, written at its tangent since #314); general.rs measured from a plane level";
const DRAFT: &str = "draft by process (Paul 29 Nov): the census part is machined, so quiddity \
    locates this draft face along its normal from its inclined line's origin (rc.4: the end plane \
    with the smaller face ids), where general.rs located it by centroid from the other end";
const REROOT: &str = "rigid-motion-invariant inclined origin (quiddity rc.4): the inclined line's \
    root is the end plane with the smaller face ids, so the same planes are located from the \
    other end";
const INCLINED_ORIGIN: &str = "located along the inclined line's normal from quiddity's line \
    origin (a datum plane on the line, else its lowest station)";
const COINCIDENT: &str = "the plane is on a hole location's station: quiddity states the span once \
    (same physical span and tolerance class)";
const OWN_FACES: &str = "the plan states the same quantity from the same reference on its own \
    support faces";
const DEPTH_PATH: &str = "the counterbore floor is conveyed by the counterbore depth from plane 2, \
    which the plan locates from datum A";
const CHAMFER: &str = "a chamfer face is deferred to the chamfer family (a later slice); general.rs \
    located it by centroid";
const SPLIT: &str = "the plan states the coplanar step and plane as two supports, both 43.75 from \
    381 (already in the census)";
const ENVELOPE: &str = "the turned envelope's overall length (quiddity stage 2)";
const ENVELOPE_CHAIN: &str = "plane 8 is stated by the turned envelope's overall length from \
    plane 3 (32), and plane 3 from datum B (14)";
const CONTRACT_FROM_DATUMS: &str = "a length between two planes (the part's outline or a \
    level), Basic only because the per-member position chain ran through it: a position is now \
    a location contract whose Basic locations quiddity plans from the datum planes themselves \
    (joint list 3.1, planner-3), so this length is an ordinary General one";
const CONTRACT_COINCIDENT: &str = "the rectangle's position contract locates each station once \
    for the holes on it (the coincident rows on 69.70.71.72.171.172 and 83.84.85.86.146.147, \
    already in the census, cover 74.75.76.77.169.170 and 88.89.90.91.144.145); these were the \
    per-member rows on the bores";
const CONVEYED_663: &str = "D8 (quiddity 87b07404): the counterbore floor 663 is conveyed by \
    its depth from the located entry 336, so it is not located from 134 as well";
const MERGED_517: &str = "D8 (quiddity 87b07404): plane 517 merges with the step 423.429, so \
    the one 43.75 from 381 on 423.429 (already in the census) states it";
const DEPTH_SPAN: &str = "D8 (quiddity 87b07404): the counterbore depth conveys the span from \
    68.73.82.87 to 393.400, so an inclined plane location no longer states it again";
const SHOULDERS: &str = "quiddity stage 3 shoulder physical faces: the shoulders 393 and 400 \
    each span two stations along X and along Y, and each station is located once on its own \
    faces (they were unlocated)";

const UNCITED_SHOULDER: &str = "a turned shoulder no geometric tolerance cites is not datum B \
    (Paul, 30 Nov: the norm), so the axis has no datum plane and quiddity's origin is its flat end \
    (the minimum end when flat): the same planes are located from that end instead of the shoulder";

/// Each listed difference: part, `lost` or `added`, the census entry, and why.
const DIFFERENCES: &[(&str, &str, &str, &str)] = &[
    (
        "fixtures/parts/pin.step",
        "lost",
        "location [2] from [1] = 20.0000 [general  0.2 -0.2]",
        UNCITED_SHOULDER,
    ),
    (
        "fixtures/parts/pin.step",
        "added",
        "location [2] from [6] = 12.0000 [general  0.2 -0.2]",
        UNCITED_SHOULDER,
    ),
    (
        "corpus:gramel/GRM-05_depth_lock_bolt.step",
        "lost",
        "location [3] from [2] = 14.0000 [general  0.2 -0.2]",
        UNCITED_SHOULDER,
    ),
    (
        "corpus:gramel/GRM-05_depth_lock_bolt.step",
        "lost",
        "location [5] from [2] = 5.0000 [general  0.1 -0.1]",
        UNCITED_SHOULDER,
    ),
    (
        "corpus:gramel/GRM-05_depth_lock_bolt.step",
        "added",
        "location [2] from [3] = 14.0000 [general  0.2 -0.2]",
        UNCITED_SHOULDER,
    ),
    (
        "corpus:gramel/GRM-05_depth_lock_bolt.step",
        "added",
        "location [5] from [3] = 19.0000 [general  0.2 -0.2]",
        UNCITED_SHOULDER,
    ),
    (
        "fixtures/parts/GRM-02_shaft.step",
        "lost",
        "location [12] from [4] = 4.7500 [general  0.1 -0.1]",
        CURVED_END,
    ),
    (
        "fixtures/parts/GRM-02_shaft.step",
        "lost",
        "location [2, 6] from [10] = 4.9000 [general  0.1 -0.1]",
        ORIGIN,
    ),
    (
        "fixtures/parts/GRM-02_shaft.step",
        "lost",
        "location [8] from [10] = 3.0000 [general  0.1 -0.1]",
        ORIGIN,
    ),
    (
        "fixtures/parts/GRM-02_shaft.step",
        "added",
        "location [10] from [2, 6] = 4.9000 [general  0.1 -0.1]",
        ORIGIN,
    ),
    (
        "fixtures/parts/GRM-02_shaft.step",
        "added",
        "location [8] from [2, 6] = 1.9000 [general  0.1 -0.1]",
        ORIGIN,
    ),
    (
        "corpus:gramel/GRM-05_depth_lock_bolt.step",
        "lost",
        "location [8] from [2] = 18.0000 [general  0.2 -0.2]",
        ENVELOPE_CHAIN,
    ),
    (
        "corpus:gramel/GRM-05_depth_lock_bolt.step",
        "added",
        "location [8] from [3] = 32.0000 [general  0.3 -0.3]",
        ENVELOPE,
    ),
    (
        "fixtures/parts/general_locations_plate.step",
        "lost",
        "location [26, 27] from [4] = 8.0000 [general  0.2 -0.2]",
        DEPTH_PATH,
    ),
    (
        "fixtures/parts/general_locations_plate.step",
        "added",
        "location [2] from [4] = 12.0000 [general  0.2 -0.2]",
        DEPTH_PATH,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [121] from [137] = 40.0000 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [141] from [554] = 114.9543 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [154] from [554] = 74.9543 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [165, 167] from [146] = 230.0000 [general  0.5 -0.5]",
        COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [171, 173] from [146] = 300.0000 [general  0.5 -0.5]",
        COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [181] from [554] = 40.0000 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [205] from [323] = 6.5367 [general  0.2 -0.2]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [211, 218] from [405] = 408.4763 [general  0.8 -0.8]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [220] from [312] = 321.8116 [general  0.5 -0.5]",
        INCLINED_ORIGIN,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [222] from [405] = 373.5243 [general  0.5 -0.5]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [304] from [552] = 40.0000 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [318] from [405] = 333.5791 [general  0.5 -0.5]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [339, 663] from [134] = 852.0000 [general  0.8 -0.8]",
        OWN_FACES,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [351] from [434] = 373.5243 [general  0.5 -0.5]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [355, 362] from [434] = 408.4763 [general  0.8 -0.8]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [367] from [390] = 6.5367 [general  0.2 -0.2]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [396] from [434] = 333.5791 [general  0.5 -0.5]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [424] from [434] = 224.6916 [general  0.5 -0.5]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [430] from [405] = 224.6916 [general  0.5 -0.5]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [627] from [146] = 415.0000 [general  0.8 -0.8]",
        COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [632, 633] from [137] = 2.0000 [general  0.1 -0.1]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [148, 149] from [234] = 155.0000 [general  0.5 -0.5]",
        COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [150, 151] from [234] = 155.0000 [general  0.5 -0.5]",
        OWN_FACES,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [165, 166] from [234] = 345.0000 [general  0.5 -0.5]",
        COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [167, 168] from [234] = 345.0000 [general  0.5 -0.5]",
        COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [279] from [347] = 15.9670 [general  0.2 -0.2]",
        INCLINED_ORIGIN,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [423, 429, 517] from [381] = 43.7500 [general  0.3 -0.3]",
        SPLIT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [453] from [474] = 156.0594 [general  0.5 -0.5]",
        CHAMFER,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [455] from [472] = 164.7559 [general  0.5 -0.5]",
        CHAMFER,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [478] from [449] = 156.0594 [general  0.5 -0.5]",
        CHAMFER,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [480] from [447] = 164.7559 [general  0.5 -0.5]",
        CHAMFER,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [137, 160, 166] from [12, 13] = 38.1000 [general  0.3 -0.3]",
        CURVED_END,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [143, 149, 156] from [12, 13] = 23.1000 [general  0.2 -0.2]",
        CURVED_END,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [152] from [12, 13] = 34.9968 [general  0.3 -0.3]",
        CURVED_END,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [154] from [12, 13] = 32.1804 [general  0.3 -0.3]",
        CURVED_END,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [158, 162] from [12, 13] = 26.2610 [general  0.2 -0.2]",
        CURVED_END,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [164] from [12, 13] = 29.0771 [general  0.2 -0.2]",
        CURVED_END,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [2, 208] from [18] = 527.0500 [general  0.8 -0.8]",
        OWN_FACES,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [4, 183] from [12, 13] = 50.8000 [general  0.3 -0.3]",
        CURVED_END,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [6, 185] from [12, 13] = 88.9000 [general  0.3 -0.3]",
        CURVED_END,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [179] from [556] = 40.0000 [general  0.3 -0.3]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [187] from [364] = 527.8962 [general  0.8 -0.8]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [202] from [310] = 527.8962 [general  0.8 -0.8]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [216] from [310] = 321.3700 [general  0.5 -0.5]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [357] from [364] = 206.5262 [general  0.5 -0.5]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [439] from [461] = 8.0000 [general  0.2 -0.2]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [137] from [121] = 40.0000 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [154] from [141] = 40.0000 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [181] from [141] = 74.9543 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [222] from [211, 218] = 34.9520 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [310] from [202] = 527.8962 [general  0.8 -0.8]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [318] from [211, 218] = 74.8972 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [323] from [205] = 6.5367 [general  0.2 -0.2]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [351] from [355, 362] = 34.9520 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [357] from [187] = 321.3700 [general  0.5 -0.5]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [364] from [187] = 527.8962 [general  0.8 -0.8]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [390] from [367] = 6.5367 [general  0.2 -0.2]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [396] from [355, 362] = 74.8972 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [405] from [211, 218] = 408.4763 [general  0.8 -0.8]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [424] from [355, 362] = 183.7847 [general  0.5 -0.5]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [430] from [211, 218] = 183.7847 [general  0.5 -0.5]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [434] from [355, 362] = 408.4763 [general  0.8 -0.8]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [461] from [439] = 8.0000 [general  0.2 -0.2]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [552] from [304] = 40.0000 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [554] from [141] = 114.9543 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [556] from [179] = 40.0000 [general  0.3 -0.3]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [632, 633] from [121] = 38.0000 [general  0.3 -0.3]",
        DRAFT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [245] from [358] = 70.9670 [general  0.3 -0.3]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [271] from [358] = 15.9670 [general  0.2 -0.2]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "added",
        "location [271] from [245] = 55.0000 [general  0.3 -0.3]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "added",
        "location [358] from [245] = 70.9670 [general  0.3 -0.3]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [97, 125] from [111] = 50.8000 [general  0.3 -0.3]",
        REROOT,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "added",
        "location [111] from [97, 125] = 50.8000 [general  0.3 -0.3]",
        REROOT,
    ),
    (
        "fixtures/parts/plate.step",
        "lost",
        "location [3] from [1] = 60.0000 [basic]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "fixtures/parts/plate.step",
        "added",
        "location [3] from [1] = 60.0000 [general  0.3 -0.3]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "fixtures/parts/plate.step",
        "lost",
        "location [5] from [0] = 100.0000 [basic]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "fixtures/parts/plate.step",
        "added",
        "location [5] from [0] = 100.0000 [general  0.3 -0.3]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "fixtures/parts/general_locations_plate.step",
        "lost",
        "location [3] from [1] = 80.0000 [basic]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "fixtures/parts/general_locations_plate.step",
        "added",
        "location [3] from [1] = 80.0000 [general  0.3 -0.3]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "fixtures/parts/general_locations_plate.step",
        "lost",
        "location [5] from [0] = 120.0000 [basic]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "fixtures/parts/general_locations_plate.step",
        "added",
        "location [5] from [0] = 120.0000 [general  0.3 -0.3]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [336] from [134] = 860.0000 [basic]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [336] from [134] = 860.0000 [general  0.8 -0.8]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [419, 420] from [161] = 70.0000 [basic]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "added",
        "location [419, 420] from [161] = 70.0000 [general  0.3 -0.3]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [242] from [482] = 780.0000 [basic]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "added",
        "location [242] from [482] = 780.0000 [general  0.8 -0.8]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "lost",
        "location [131] from [0] = 482.6000 [basic]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "corpus:nist/nist_ctc_05_asme1_rd.stp",
        "added",
        "location [131] from [0] = 482.6000 [general  0.8 -0.8]",
        CONTRACT_FROM_DATUMS,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [69, 70] from [234] = 345.0000 [basic]",
        CONTRACT_COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [74, 75] from [234] = 345.0000 [basic]",
        CONTRACT_COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [83, 84] from [234] = 155.0000 [basic]",
        CONTRACT_COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [88, 89] from [234] = 155.0000 [basic]",
        CONTRACT_COINCIDENT,
    ),
    (
        "corpus:nist/nist_ctc_02_asme1_rc.stp",
        "lost",
        "location [663] from [134] = 852.0000 [general  0.8 -0.8]",
        CONVEYED_663,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [517] from [381] = 43.7500 [general  0.3 -0.3]",
        MERGED_517,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "lost",
        "location [393, 400] from [68, 73, 82, 87] = 20.0000 [general  0.2 -0.2]",
        DEPTH_SPAN,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "added",
        "location [393, 395, 400, 402] from [482] = 75.0000 [general  0.3 -0.3]",
        SHOULDERS,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "added",
        "location [393, 398, 399, 400, 405, 406] from [482] = 225.0000 [general  0.5 -0.5]",
        SHOULDERS,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "added",
        "location [393, 398] from [234] = 190.0000 [general  0.5 -0.5]",
        SHOULDERS,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "added",
        "location [393, 399] from [234] = 120.0000 [general  0.3 -0.3]",
        SHOULDERS,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "added",
        "location [400, 405] from [234] = 310.0000 [general  0.5 -0.5]",
        SHOULDERS,
    ),
    (
        "corpus:nist/nist_ctc_04_asme1_rd.stp",
        "added",
        "location [400, 406] from [234] = 380.0000 [general  0.5 -0.5]",
        SHOULDERS,
    ),
];

fn path(name: &str) -> Option<PathBuf> {
    match name.strip_prefix("corpus:") {
        Some(rel) => {
            let root = std::env::var_os("SPECIFY_CORPUS")
                .or_else(|| std::env::var_os("QUIDDITY_CORPUS"))?;
            Some(PathBuf::from(root).join(rel)).filter(|p| p.is_file())
        }
        None => Some(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join(name),
        ),
    }
}

fn faces(row: &Map<String, Value>, key: &str) -> Vec<u64> {
    let mut v: Vec<u64> = row
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect();
    v.sort_unstable();
    v
}

fn tolerance(row: &Map<String, Value>) -> String {
    if row.get("basic") == Some(&json!(true)) {
        return "basic".into();
    }
    let field = |k: &str| row.get(k).map_or(String::new(), |v| v.to_string());
    let prefix = if row.get("general") == Some(&json!(true)) {
        "general "
    } else {
        ""
    };
    format!(
        "{prefix}{} {} {}",
        field("fit"),
        field("upper"),
        field("lower")
    )
    .trim()
    .to_string()
}

/// A census entry split around its nominal: the text before, the nominal, the text after; None
/// for an entry without one (a refused approval).
fn split_nominal(entry: &str) -> Option<(&str, f64, &str)> {
    let (head, rest) = entry.split_once(" = ")?;
    let (number, tail) = rest.split_once(" [")?;
    Some((head, number.parse().ok()?, tail))
}

/// Whether the recorded entry `recorded` is the current `entry`, whose nominal before it was
/// written to four decimals is `raw` (#320): the text either side of the nominal exactly, and
/// the computed nominal within half the recorded last place (plus `common::NEAR`), so a value
/// on a rounding tie, whose last digits differ by platform, still matches.
fn same_entry(recorded: &str, entry: &str, raw: Option<f64>) -> bool {
    match (split_nominal(recorded), split_nominal(entry), raw) {
        (Some((rh, rn, rt)), Some((h, _, t)), Some(raw)) => {
            rh == h && rt == t && (raw - rn).abs() <= 0.5e-4 + common::NEAR
        }
        _ => recorded == entry,
    }
}

/// Each census entry, with its computed nominal before it was written to four decimals.
fn census(file: &Path) -> BTreeMap<String, Option<f64>> {
    let loaded = part::load(file, None).unwrap();
    let analysis = api::analyse(&loaded).unwrap();
    let given = json!({"part.material": "steel"});
    let mut answers = rules::with_all_defaults(&analysis, given.as_object().unwrap()).unwrap();
    // A default approval that `apply` refuses (its suggestion disagrees) is answered none and
    // recorded, so the rest of the part is still counted.
    let mut refused = BTreeMap::new();
    let intent = loop {
        match rules::apply(&analysis, &answers) {
            Ok(intent) => break intent,
            Err(e) => {
                let message = e.to_string();
                let id = message
                    .split_once(": choose ")
                    .map(|(id, _)| id.trim_start_matches("invalid: ").to_string())
                    .filter(|id| answers.contains_key(id))
                    .unwrap_or_else(|| panic!("{}: {message}", file.display()));
                answers.insert(id, json!("none"));
                refused.insert(format!("refused approval: {message}"), None);
            }
        }
    };
    refused.extend(
        intent
            .requirements
            .iter()
            .chain(&intent.general)
            .filter(|r| !r.contains_key("not_written_reason"))
            .filter_map(|r| {
                let kind = r.get("kind").and_then(Value::as_str)?;
                if !matches!(kind, "size" | "location") {
                    return None;
                }
                let nominal = r
                    .get("nominal")
                    .or_else(|| r.get("distance"))
                    .and_then(Value::as_f64)?;
                Some((
                    format!(
                        "{kind} {:?} from {:?} = {:.4} [{}]",
                        faces(r, "faces"),
                        faces(r, "reference"),
                        nominal,
                        tolerance(r)
                    ),
                    Some(nominal),
                ))
            }),
    );
    refused
}

#[test]
fn the_planner_states_every_dimension_the_census_recorded() {
    let record = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/census/census.json");
    let write = std::env::var_os("CENSUS_WRITE").is_some();
    let recorded: BTreeMap<String, BTreeSet<String>> = if write {
        BTreeMap::new()
    } else {
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap()
    };
    let mut now = BTreeMap::new();
    let mut unexplained = Vec::new();
    for name in PARTS {
        let Some(file) = path(name) else {
            eprintln!("skipping {name}: set SPECIFY_CORPUS");
            continue;
        };
        let current = census(&file);
        if let Some(before) = recorded.get(name) {
            // Entries match by `same_entry`: computed nominals within a tolerance (#320).
            let in_current =
                |recorded: &str| current.iter().any(|(e, raw)| same_entry(recorded, e, *raw));
            let in_before =
                |entry: &str, raw: Option<f64>| before.iter().any(|b| same_entry(b, entry, raw));
            for lost in before.iter().filter(|b| !in_current(b)) {
                let listed = DIFFERENCES
                    .iter()
                    .any(|(p, c, e, _)| *p == name && *c == "lost" && e == lost);
                if !listed {
                    unexplained.push(format!("{name}: lost {lost}"));
                }
            }
            for (added, raw) in current.iter().filter(|(e, raw)| !in_before(e, **raw)) {
                let listed = DIFFERENCES
                    .iter()
                    .any(|(p, c, e, _)| *p == name && *c == "added" && same_entry(e, added, *raw));
                if !listed {
                    unexplained.push(format!("{name}: added {added}"));
                }
            }
            for (p, c, e, _) in DIFFERENCES.iter().filter(|(p, ..)| *p == name) {
                let holds = match *c {
                    "lost" => before.contains(*e) && !in_current(e),
                    _ => {
                        let added = current
                            .iter()
                            .find(|(entry, raw)| same_entry(e, entry, **raw));
                        added.is_some_and(|(entry, raw)| !in_before(entry, *raw))
                    }
                };
                if !holds {
                    unexplained.push(format!("{p}: listed {c} no longer holds: {e}"));
                }
            }
        }
        now.insert(
            name.to_string(),
            current.into_keys().collect::<BTreeSet<_>>(),
        );
    }
    if write {
        std::fs::create_dir_all(record.parent().unwrap()).unwrap();
        std::fs::write(&record, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
        return;
    }
    assert!(
        unexplained.is_empty(),
        "census differences not listed:\n{}",
        unexplained.join("\n")
    );
}
