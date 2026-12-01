use super::*;

fn lm10uu() -> (LoadedPart, Intent, Map<String, Json>) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/freecad/bearing-lm10uu.step.gz");
    let loaded = crate::part::load(&path, None).unwrap();
    let analysis = crate::api::analyse(&loaded).unwrap();
    let answers = serde_json::json!({"part.material":"6061-T6"});
    let answers = answers.as_object().unwrap().clone();
    let intent = crate::rules::apply_with_defaults(&analysis, &answers, true).unwrap();
    (loaded, intent, answers)
}

#[test]
fn upstream_reader_keeps_three_independent_lands_on_a_multi_face_datum() {
    let (loaded, intent, _) = lm10uu();
    let source = Source::of(&loaded.bytes).unwrap();
    let (model, _) = part_pmi(&loaded, &intent, &source.read.parts[0], Mode::Replace, &[]).unwrap();
    // Exercise haecceity directly, without Specify's write/annotation pipeline.
    let (edit, _) = pmi::write(
        &source.doc,
        &source.defs,
        &[(PartId(0), model)],
        Mode::Replace,
        PresentationPolicy::RemovePresentation,
    )
    .unwrap();
    let raw = Document::parse(source.doc.apply(&edit).unwrap().bytes).unwrap();
    let read = pmi::read(&raw, &source.defs).unwrap();
    let p = &read.parts[0];
    let faces = |id: FeatureId| {
        let Feature::Items(items) = &p.features[id.0] else {
            panic!("expected face-supported feature");
        };
        items
            .iter()
            .map(|a| match a {
                Anchor::Face(f) => f.0,
                _ => panic!("expected face anchor"),
            })
            .collect::<Vec<_>>()
    };
    let mut lands: Vec<_> = p
        .dimensions
        .iter()
        .filter_map(|d| {
            let DimensionKind::Size {
                feature,
                kind: SizeKind::Diameter,
                ..
            } = d.kind
            else {
                return None;
            };
            matches!(&d.nominal.as_ref()?.quantity, pmi::Quantity::Length(l) if l.mm() == 19.0)
                .then(|| faces(feature))
        })
        .collect();
    // The order is the plan's (quiddity 939f4ad6 plans the lands in face order); the three
    // lands are what is checked.
    lands.sort();
    assert_eq!(lands, [vec![0], vec![4], vec![8]]);
    let a = p
        .datums
        .iter()
        .find(|d| d.label().to_string() == "A")
        .unwrap();
    assert_eq!(
        faces(a.feature().expect("datum A has a feature")),
        [0, 4, 8],
        "datum A still collects every land"
    );
}

#[test]
fn lm10uu_semantics_match_the_v042_workaround_build_except_the_bore_steps() {
    let (loaded, intent, answers) = lm10uu();
    let (bytes, _) = write_bytes(&loaded, &intent, Some(&answers)).unwrap();
    let back = crate::part::load_bytes("lm10uu.step", bytes).unwrap();
    let source = Source::of(&back.bytes).unwrap();
    let p = &source.read.parts[0];
    let model = serde_json::to_value(p).unwrap();
    // Compare semantic supports, not run-local feature indices or STEP record IDs.
    fn expand(value: &Json, model: &Json) -> Json {
        match value {
            Json::Array(items) => Json::Array(items.iter().map(|v| expand(v, model)).collect()),
            Json::Object(fields) => Json::Object(
                fields
                    .iter()
                    .map(|(key, value)| {
                        let value = if let Some(id) = value.as_u64() {
                            match key.as_str() {
                                "feature" | "from" | "to" => {
                                    let mut items = model["features"][id as usize]["items"]
                                        .as_array()
                                        .expect("face-supported LM10UU feature")
                                        .clone();
                                    items.sort_by_key(Json::to_string);
                                    Json::Array(items)
                                }
                                "datum" => model["datums"][id as usize]["label"].clone(),
                                _ => value.clone(),
                            }
                        } else {
                            expand(value, model)
                        };
                        (key.clone(), value)
                    })
                    .collect(),
            ),
            _ => value.clone(),
        }
    }
    let mut actual = serde_json::json!({
        "characteristic_count": crate::characteristics::read(&back).unwrap().len()
    });
    for area in ["dimensions", "tolerances", "datums"] {
        let mut rows = expand(&model[area], &model).as_array().unwrap().clone();
        rows.sort_by_key(Json::to_string);
        actual[area] = Json::Array(rows);
    }
    let mut expected: Json = serde_json::from_str(include_str!(
        "../../tests/fixtures/freecad/lm10uu-v042-semantics.json"
    ))
    .unwrap();
    // Keep the historical baseline intact; the intentional semantic changes are listed here.
    // quiddity 939f4ad6 recognises the bearing bore's steps at both ends: the ⌀16.4 × 1.4
    // recess at each end (counterbore on 18, far_steps.0 on 10) and the ⌀11.2 × 0.7 lip
    // inside each (lips.0 on 16, far_lips.0 on 12). Each step's diameter is on its own
    // cylinder (quiddity's `stage`), not on the whole hole, and each step's depth is from the
    // end face it opens on (19, 9), not a length along the cylinders or a plane location
    // from face 11; the overall length is from face 9.
    let dimension = |kind: Json, value: &str| {
        json!({"kind": kind, "modifiers": [], "principle": null, "qualifier": null,
            "tolerance": "none", "nominal": {"decimal_places": null,
            "quantity": {"length": {"unit": "millimetre", "value": value}}}})
    };
    let location = |from: usize, to: usize, value: &str| {
        dimension(
            json!({"location": {"from": [{"face": from}], "to": [{"face": to}],
                "kind": "linear distance", "path": null, "directed": false, "angle": null}}),
            value,
        )
    };
    let diameter = |faces: &[usize], value: &str| {
        let faces: Vec<_> = faces.iter().map(|f| json!({"face": f})).collect();
        dimension(
            json!({"size": {"feature": faces, "kind": "diameter", "path": null, "angle": null}}),
            value,
        )
    };
    let dimensions = expected["dimensions"].as_array_mut().unwrap();
    let before = dimensions.len();
    dimensions.retain(|d| {
        let size = &d["kind"]["size"];
        let whole = json!([{"face": 10}, {"face": 14}, {"face": 18}]);
        let from_11 = d["kind"]["location"]["from"] == json!([{"face": 11}])
            && [9, 13, 15, 17, 19]
                .iter()
                .any(|&f| d["kind"]["location"]["to"] == json!([{"face": f}]));
        let on_hole = size["feature"] == whole
            && (size["kind"] == "curve length"
                || d["nominal"]["quantity"]["length"]["value"] == "16.4");
        !from_11 && !on_hole
    });
    assert_eq!(before - dimensions.len(), 7, "the baseline rows replaced");
    // Nothing cites the bearing's end face 11, so it is not datum B (Paul, 30 Nov: the norm)
    // and the four groove lengths run from the axis's flat end, face 9, not from 11.
    let regrooved = dimensions.len();
    dimensions.retain(|d| {
        d["kind"]["location"]["from"] != json!([{"face": 11}])
            || ![1, 3, 5, 7]
                .iter()
                .any(|&f| d["kind"]["location"]["to"] == json!([{"face": f}]))
    });
    assert_eq!(regrooved - dimensions.len(), 4, "the lengths from face 11");
    dimensions.extend([
        location(19, 17, "1.4"),
        location(19, 15, "0.7"),
        location(9, 11, "1.4"),
        location(9, 13, "0.7"),
        location(9, 19, "29."),
        diameter(&[18], "16.4"),
        diameter(&[10], "16.4"),
        diameter(&[16], "11.2"),
        diameter(&[12], "11.2"),
    ]);
    // The ⌀10 h11 bore is on the bore alone, not on the recesses (18, 10) its steps' own
    // ⌀16.4 sizes stand on (#372).
    let bore: Vec<_> = dimensions
        .iter_mut()
        .filter(|d| {
            d["kind"]["size"]["feature"] == json!([{"face": 10}, {"face": 14}, {"face": 18}])
                && d["nominal"]["quantity"]["length"]["value"] == "10."
        })
        .map(|d| d["kind"]["size"]["feature"] = json!([{"face": 14}]))
        .collect();
    assert_eq!(bore.len(), 1, "the baseline's ⌀10 bore");
    expected["datums"]
        .as_array_mut()
        .unwrap()
        .retain(|d| d["label"] != "B");
    // Two more diameters than the baseline (21 characteristics), and no datum B.
    expected["characteristic_count"] = json!(22);
    expected["dimensions"]
        .as_array_mut()
        .unwrap()
        .sort_by_key(Json::to_string);
    // The four groove lengths from face 9 are computed: compared as numbers (#320), then
    // left out of the row-for-row comparison.
    let from_9 = |d: &Json, to: usize| {
        d["kind"]["location"]["from"] == json!([{"face": 9}])
            && d["kind"]["location"]["to"] == json!([{"face": to}])
    };
    let rows = actual["dimensions"].as_array_mut().unwrap();
    for (to, length) in [(1, 25.5), (3, 24.2), (5, 4.8), (7, 3.5)] {
        let found: Vec<f64> = rows
            .iter()
            .filter(|d| from_9(d, to))
            .map(|d| {
                d["nominal"]["quantity"]["length"]["value"]
                    .as_str()
                    .unwrap()
                    .parse()
                    .unwrap()
            })
            .collect();
        assert_eq!(found.len(), 1, "one length from face 9 to {to}: {found:?}");
        assert!((found[0] - length).abs() < 1e-6, "9 to {to}: {found:?}");
        rows.retain(|d| !from_9(d, to));
    }
    assert_eq!(
        actual, expected,
        "semantic content must survive workaround removal"
    );
}

#[test]
fn write_report_exemptions_are_additive_and_use_written_entity_ids() {
    let mut report = WriteReport {
        output: "out.step".into(),
        written: vec![],
        not_written: vec![],
        waiting: vec![],
        warnings: vec![],
        geometry_carrier_exemptions: vec![],
        presentation_warnings: vec![],
        preserved_normalizations: vec![],
        retained_shared: vec![],
        saved_view_findings: vec![],
    };
    assert!(
        report
            .to_dict()
            .get("geometry_carrier_exemptions")
            .is_none()
    );
    assert!(report.to_dict().get("presentation_warnings").is_none());
    assert!(report.to_dict().get("preserved_normalizations").is_none());
    assert!(report.to_dict().get("retained_shared").is_none());
    report.retained_shared.push(301);
    assert_eq!(report.to_dict()["retained_shared"], json!([301]));
    assert!(report.to_dict().get("saved_view_findings").is_none());
    report.saved_view_findings.push(SavedViewFinding {
        kind: "fact".into(),
        part: Some(0),
        ids: vec![],
        entity: "draughting_model".into(),
        detail: "Notes saved view was not written".into(),
    });
    assert_eq!(
        report.to_dict()["saved_view_findings"],
        json!([{"kind":"fact","part":0,"ids":[],"entity":"draughting_model","detail":"Notes saved view was not written"}])
    );
    report
        .presentation_warnings
        .push("feature note glyphs could not be drawn".into());
    report
        .preserved_normalizations
        .push(PreservedNormalization {
            id: 77,
            normalization: "legacy-endpoint-retirement".into(),
        });
    assert_eq!(
        report.to_dict()["presentation_warnings"],
        json!(["feature note glyphs could not be drawn"])
    );
    assert_eq!(
        report.to_dict()["preserved_normalizations"],
        json!([{"id":77,"normalization":"legacy-endpoint-retirement"}])
    );
    report
        .geometry_carrier_exemptions
        .push(GeometryCarrierExemption {
            part: 2,
            condition: "shared-carrier-controlled-pair".into(),
            aspect: 123,
            feature: 45,
        });
    assert_eq!(
        report.to_dict()["geometry_carrier_exemptions"],
        json!([{
            "part":2,"condition":"shared-carrier-controlled-pair","aspect":123,"feature":45
        }])
    );
}

#[test]
fn authored_standalone_composition_members_remain_features_on_read() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parts/plate.step");
    let loaded = crate::part::load(&path, None).unwrap();
    let source = Source::of(&loaded.bytes).unwrap();
    let face = |f| Anchor::Face(FaceIndex(f));
    let mut model = PartPmi::default();
    model.features = vec![
        Feature::Items(vec![face(0)]),
        Feature::Items(vec![face(1)]),
        Feature::Items(vec![face(0), face(1)]),
    ];
    let (edit, _) = pmi::write(
        &source.doc,
        &source.defs,
        &[(PartId(0), model)],
        Mode::Add,
        PresentationPolicy::RemovePresentation,
    )
    .unwrap();
    let bytes = source.doc.apply(&edit).unwrap().bytes;
    let doc = Document::parse(bytes.clone()).unwrap();
    assert!(doc.ids().any(|id| matches!(doc.get(id), Some(haecceity::p21::RawEntity::Simple { name, attributes, .. })
        if name == "SHAPE_ASPECT" && attributes.first() == Some(&haecceity::p21::Attribute::String("haecceity.feature/1".into())))));
    let read = pmi::read(&doc, &source.defs).unwrap();
    for faces in [vec![0], vec![1], vec![0, 1]] {
        assert!(read.parts[0].features.iter().any(|f| match f {
            Feature::Items(items) => items == &faces.iter().map(|&f| face(f)).collect::<Vec<_>>(),
            _ => false,
        }));
    }
    let loaded = crate::part::load_bytes("standalone.step", bytes).unwrap();
    let reading = crate::existing::read(&loaded).unwrap();
    assert!(
        reading.existing(&loaded).unwrap().is_empty(),
        "standalone supports do not invent requirements"
    );
    assert!(reading.findings().is_empty());
}

#[test]
fn add_upgrade_refusal_reaches_specify_without_retrying_replace() {
    let source = Source::of(include_bytes!("../../tests/fixtures/parts/plate.step")).unwrap();
    // A legacy AP214 producer using PRODUCT_TYPE, with foreign semantic PMI.
    let mut foreign = PartPmi::default();
    foreign
        .features
        .push(Feature::Items(vec![Anchor::Face(FaceIndex(0))]));
    foreign
        .datums
        .push(Datum::new(DatumLabel::new("A").unwrap(), Some(FeatureId(0)), vec![]).unwrap());
    let (edit, _) = pmi::write(
        &source.doc,
        &source.defs,
        &[(PartId(0), foreign)],
        Mode::Replace,
        PresentationPolicy::RemovePresentation,
    )
    .unwrap();
    let doc = Document::parse(source.doc.apply(&edit).unwrap().bytes).unwrap();
    let mut legacy = p21::Edit::new();
    legacy.set_file_schema(vec!["AUTOMOTIVE_DESIGN".into()]);
    let product = doc
        .ids()
        .find(
            |&id| matches!(doc.get(id), Some(RawEntity::Simple { name, .. }) if name == "PRODUCT"),
        )
        .unwrap();
    legacy.add(p21::simple(
        "PRODUCT_TYPE",
        vec![
            Attribute::String("legacy".into()),
            Attribute::String("".into()),
            Attribute::List(vec![Attribute::EntityRef(product)]),
        ],
    ));
    let bytes = doc.apply(&legacy).unwrap().bytes;
    let loaded = part::load_bytes("legacy-foreign.step", bytes.clone()).unwrap();
    let mut intent = Intent::new(serde_json::to_value(&loaded.binding).unwrap());
    intent.part.insert("material".into(), json!("steel"));
    let error = write_bytes(&loaded, &intent, None).unwrap_err();
    assert!(matches!(&error, WriteError::Refused(_)), "{error}");
    let message = error.to_string();
    assert!(
        message.contains("Add would change original entities"),
        "{message}"
    );
    assert!(
        message.contains(
            "AP214 keyword rewrite PRODUCT_TYPE -> PRODUCT_RELATED_PRODUCT_CATEGORY on entity #"
        ),
        "{message}"
    );
    assert!(message.contains("Replace re-authors that PMI"), "{message}");
    assert_eq!(loaded.bytes.as_slice(), bytes);
}

#[test]
fn drill_point_depth_ends_at_the_cylindrical_shoulder_not_the_cone_length() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/nist/nist_ctc_01_asme1_ap242.stp.gz");
    let loaded = crate::part::load(&path, None).unwrap();
    let input = crate::dimensioning::input(&loaded.part).unwrap();
    let hole = input
        .holes
        .iter()
        .find(|h| h.bottom == quiddity::features::holes::Bottom::DrillPoint)
        .unwrap();
    let required = {
        let mut required = quiddity::dimensioning::Required::new(
            "test:drill-point.depth".into(),
            quiddity::dimensioning::Kind::Size {
                feature: hole.support.feature.clone(),
                role: "bore.depth".into(),
                kind: quiddity::dimensioning::SizeKind::Length,
            },
            hole.depth.unwrap(),
            1,
            quiddity::dimensioning::Tolerance::General,
        );
        required.covers = vec![hole.support.feature.clone()];
        // The plan names the faces a depth starts from (quiddity 0.7.0-rc.3).
        required.start = start_of(hole, &required);
        required
    };
    let mut planned = crate::dimensioning::Planned {
        required,
        supports: vec![hole.support.clone()],
        groups: Default::default(),
        frame: input.frame,
        witnesses: None,
    };
    let mut features = Vec::new();
    let kind = planned_depth_kind(
        &planned,
        &input,
        &loaded.part,
        &mut Features(&mut features),
        &mut PartPmi::default(),
        &LengthUnit::Millimetre,
    )
    .unwrap();
    let DimensionKind::Location {
        from,
        to,
        kind: LocationKind::LinearDistance,
        ..
    } = kind
    else {
        panic!("straight depth expected");
    };
    assert!(
        matches!(&features[from.0], Feature::Items(a) if a.iter().all(|a| matches!(a, Anchor::Face(_))))
    );
    assert!(
        matches!(&features[to.0], Feature::Items(a) if a.iter().all(|a| matches!(a, Anchor::Edge(_))))
    );
    let mut model = PartPmi::default();
    model.features = features.clone();
    model.dimensions = vec![{
        let mut dimension = Dimension::new(kind, DimTolerance::None);
        dimension.nominal = Some(mm(planned.required.nominal, &LengthUnit::Millimetre).unwrap());
        dimension
    }];
    let source = Source::of(&loaded.bytes).unwrap();
    let (edit, _) = pmi::write(
        &source.doc,
        &source.defs,
        &[(PartId(0), model)],
        Mode::Replace,
        PresentationPolicy::RemovePresentation,
    )
    .unwrap();
    let bytes = source.doc.apply(&edit).unwrap().bytes;
    assert!(
        std::str::from_utf8(&bytes)
            .unwrap()
            .contains("DIMENSIONAL_LOCATION('linear distance'")
    );
    let read = pmi::read(&Document::parse(bytes).unwrap(), &source.defs).unwrap();
    assert!(matches!(
        read.parts[0].dimensions[0].kind,
        DimensionKind::Location {
            kind: LocationKind::LinearDistance,
            ..
        }
    ));

    // A genuine curve length still follows the existing single-feature path.
    let quiddity::dimensioning::Kind::Size { role, .. } = &mut planned.required.kind else {
        unreachable!()
    };
    *role = "curve.length".into();
    let kind = planned_kind(
        &planned,
        &mut Features(&mut features),
        &mut Vec::new(),
        &LengthUnit::Millimetre,
        &[],
    )
    .unwrap();
    assert!(matches!(
        kind,
        DimensionKind::Size {
            kind: SizeKind::CurveLength,
            ..
        }
    ));
}

#[test]
fn enlargement_depth_roles_measure_between_their_own_parallel_planes() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/revisions/complex_counterbore.new.step.gz");
    let loaded = crate::part::load(&path, None).unwrap();
    let original = crate::dimensioning::input(&loaded.part).unwrap();
    // Exercise the lowering contract for each cylindrical enlargement role on
    // a real 12 mm x 3 mm recess; their independent dimension semantics agree.
    for prefix in ["counterbore", "spotface", "outer_steps.0"] {
        let mut input = original.clone();
        let hole = &mut input.holes[0];
        for detail in &mut hole.details {
            detail.role = detail.role.replace("counterbore", prefix);
        }
        let required = {
            let mut required = quiddity::dimensioning::Required::new(
                format!("test:{prefix}.depth"),
                quiddity::dimensioning::Kind::Size {
                    feature: hole.support.feature.clone(),
                    role: format!("{prefix}.depth"),
                    kind: quiddity::dimensioning::SizeKind::Length,
                },
                3.,
                1,
                quiddity::dimensioning::Tolerance::General,
            );
            required.covers = vec![hole.support.feature.clone()];
            // The plan names the faces a depth starts from (quiddity 0.7.0-rc.3).
            required.start = start_of(hole, &required);
            required
        };
        let planned = crate::dimensioning::Planned {
            required,
            supports: vec![hole.support.clone()],
            groups: Default::default(),
            frame: input.frame,
            witnesses: None,
        };
        let mut features = Vec::new();
        let kind = planned_depth_kind(
            &planned,
            &input,
            &loaded.part,
            &mut Features(&mut features),
            &mut PartPmi::default(),
            &LengthUnit::Millimetre,
        )
        .unwrap();
        let DimensionKind::Location {
            from,
            to,
            kind: LocationKind::LinearDistance,
            path: None,
            ..
        } = kind
        else {
            panic!("{prefix}: straight location required");
        };
        let plane = |id: FeatureId| {
            let Feature::Items(anchors) = &features[id.0] else {
                panic!("plane support");
            };
            assert_eq!(anchors.len(), 1);
            let Anchor::Face(f) = anchors[0] else {
                panic!("real planar face");
            };
            let haecceity::geom::Surface::Plane { frame } = &loaded.part.faces[f.0].surface else {
                panic!("plane");
            };
            frame
        };
        let (a, b) = (plane(from), plane(to));
        assert!(haecceity::geom::dot(a.z, b.z).abs() > 0.999999);
        let depth = haecceity::geom::dot(haecceity::geom::sub(a.origin, b.origin), a.z).abs();
        assert!((depth - 3.).abs() < 1e-8, "{prefix}: {depth}");
    }
}

#[test]
fn an_oblique_counterbore_entry_uses_a_derived_axial_point() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/nist/nist_ctc_02_asme1_ap242.stp.gz");
    let loaded = crate::part::load(&path, None).unwrap();
    let input = crate::dimensioning::input(&loaded.part).unwrap();
    let hole = input
        .holes
        .iter()
        .find(|h| h.support.feature == "hole:98.99.101.102.374.375")
        .unwrap();
    let planned = crate::dimensioning::Planned {
        required: {
            let mut required = quiddity::dimensioning::Required::new(
                "test:oblique-counterbore.depth".into(),
                quiddity::dimensioning::Kind::Size {
                    feature: hole.support.feature.clone(),
                    role: "counterbore.depth".into(),
                    kind: quiddity::dimensioning::SizeKind::Length,
                },
                21.484724,
                1,
                quiddity::dimensioning::Tolerance::General,
            );
            required.covers = vec![hole.support.feature.clone()];
            required
        },
        supports: vec![hole.support.clone()],
        groups: Default::default(),
        frame: input.frame,
        witnesses: None,
    };
    let mut intent = Intent::new(serde_json::to_value(&loaded.binding).unwrap());
    intent.general.push(
        json!({"kind":"size", "feature":hole.support.feature,
        "faces":hole.support.faces, "nominal":21.484724, "general":true, "planner":planned})
        .as_object()
        .unwrap()
        .clone(),
    );
    let (written, report) = write_bytes(&loaded, &intent, None).unwrap();
    assert!(
        !std::str::from_utf8(&written)
            .unwrap()
            .contains("specify-pmi:depth axis point")
    );
    assert!(report.not_written.is_empty(), "{:?}", report.not_written);
    assert!(
        std::str::from_utf8(&written)
            .unwrap()
            .contains("DERIVED_SHAPE_ASPECT('axis point'")
    );
    // A plan that disagrees with the geometry (the pre-0.5.3 figure) is not written
    // rather than corrected.
    let mut stale = planned.clone();
    stale.required.nominal = 23.49;
    let error = planned_depth_kind(
        &stale,
        &input,
        &loaded.part,
        &mut Features(&mut Vec::new()),
        &mut PartPmi::default(),
        &LengthUnit::Millimetre,
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("differs from the axis/entry depth"),
        "{error}"
    );
    let mut features = Vec::new();
    let mut model = PartPmi::default();
    let kind = planned_depth_kind(
        &planned,
        &input,
        &loaded.part,
        &mut Features(&mut features),
        &mut model,
        &LengthUnit::Millimetre,
    )
    .unwrap();
    let DimensionKind::Location {
        from,
        to,
        kind: LocationKind::LinearDistance,
        ..
    } = kind
    else {
        panic!("straight depth");
    };
    let Feature::Derived {
        geometry: Some(g), ..
    } = features[from.0]
    else {
        panic!("derived entry point");
    };
    let geometry = &model.geometry[model.derived_geometry[g.0].supplemental[0].0];
    let pmi::GeometryValue::List(coords) = &geometry.item.leaves[0].1[1] else {
        panic!("Cartesian point");
    };
    let coords: Vec<_> = coords
        .iter()
        .map(|v| match v {
            pmi::GeometryValue::Real(n) => n.to_f64(),
            _ => panic!("coordinate"),
        })
        .collect();
    // The actual axis/entry-plane intersection, not the tilted ellipse's extreme.
    assert!((coords[0] + 203.515275872).abs() < 1e-7);
    assert!((planned.required.nominal - 21.484724).abs() < 1e-9);
    let haecceity::geom::Surface::Plane { frame } = loaded.part.faces[619].surface else {
        panic!("entry plane");
    };
    assert!(
        haecceity::geom::dot(
            haecceity::geom::sub([coords[0], coords[1], coords[2]], frame.origin),
            frame.z
        )
        .abs()
            < 1e-7
    );
    assert!((coords[1] - 200.).abs() < 1e-7);
    assert!((coords[2] + 185.).abs() < 1e-7);
    let mut repeated_features = Vec::new();
    let mut repeated_model = PartPmi::default();
    let repeated = planned_depth_kind(
        &planned,
        &input,
        &loaded.part,
        &mut Features(&mut repeated_features),
        &mut repeated_model,
        &LengthUnit::Millimetre,
    )
    .unwrap();
    assert_eq!(repeated, kind);
    assert_eq!(repeated_features, features);
    assert_eq!(repeated_model, model);
    let Feature::Items(anchors) = &features[to.0] else {
        panic!("counterbore shoulder plane");
    };
    assert!(anchors.iter().all(|a| matches!(a, Anchor::Face(_))));
    model.features = features;
    model.dimensions.push({
        let mut dimension = Dimension::new(kind, DimTolerance::None);
        dimension.nominal = Some(mm(planned.required.nominal, &LengthUnit::Millimetre).unwrap());
        dimension
    });
    let source = Source::of(&loaded.bytes).unwrap();
    let (edit, _) = pmi::write(
        &source.doc,
        &source.defs,
        &[(PartId(0), model)],
        Mode::Replace,
        PresentationPolicy::RemovePresentation,
    )
    .unwrap();
    let bytes = source.doc.apply(&edit).unwrap().bytes;
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.contains("DIMENSIONAL_LOCATION('linear distance'"));
    assert!(text.contains("DERIVED_SHAPE_ASPECT("));
    assert!(text.contains("CONSTRUCTIVE_GEOMETRY_REPRESENTATION("));
    let read = pmi::read(&Document::parse(bytes).unwrap(), &source.defs).unwrap();
    let d = read.parts[0]
        .dimensions
        .iter()
        .find(|d| {
            matches!(&d.nominal.as_ref().unwrap().quantity,
        pmi::Quantity::Length(n) if (n.mm()-21.484724).abs()<1e-8)
        })
        .unwrap();
    let DimensionKind::Location { from, .. } = d.kind else {
        panic!("linear location on readback");
    };
    assert!(matches!(
        read.parts[0].features[from.0],
        Feature::Derived {
            geometry: Some(_),
            ..
        }
    ));
}

#[test]
fn unresolved_pattern_depth_rolls_back_its_partial_endpoint_geometry() {
    let loaded = crate::part::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/parts/electronics-enclosure-base.step.gz"),
        None,
    )
    .unwrap();
    let input = crate::dimensioning::input(&loaded.part).unwrap();
    let hole = input.holes.iter().find(|h| h.depth == Some(8.)).unwrap();
    let planned = crate::dimensioning::Planned {
        required: {
            let mut required = quiddity::dimensioning::Required::new(
                "test:unresolved-pattern.depth".into(),
                quiddity::dimensioning::Kind::Size {
                    feature: hole.support.feature.clone(),
                    role: "bore.depth".into(),
                    kind: quiddity::dimensioning::SizeKind::Length,
                },
                8.,
                2,
                quiddity::dimensioning::Tolerance::General,
            );
            required.covers = vec![hole.support.feature.clone(), "missing hole".into()];
            // The plan names the faces a depth starts from (quiddity 0.7.0-rc.3).
            required.start = start_of(hole, &required);
            required
        },
        supports: vec![hole.support.clone()],
        groups: Default::default(),
        frame: input.frame,
        witnesses: None,
    };
    let mut features = vec![Feature::Items(vec![Anchor::Face(FaceIndex(0))])];
    let prior = features.clone();
    let mut model = PartPmi::default();
    let error = planned_depth_kind(
        &planned,
        &input,
        &loaded.part,
        &mut Features(&mut features),
        &mut model,
        &LengthUnit::Millimetre,
    )
    .unwrap_err();
    assert!(error.to_string().contains("missing hole"));
    assert_eq!(features, prior);
    assert_eq!(model, PartPmi::default());
}

#[test]
fn a_circular_entry_wins_over_a_conservative_cylinder_trim_bound() {
    use haecceity::geom::{Curve, Surface, dot, sub};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/resume_alpha7/cgb217.step.gz");
    let loaded = crate::part::load(&path, None).unwrap();
    let input = crate::dimensioning::input(&loaded.part).unwrap();
    let hole = input
        .holes
        .iter()
        .find(|h| h.support.feature == "hole:105.106")
        .unwrap();
    let planned = crate::dimensioning::Planned {
        required: {
            let mut required = quiddity::dimensioning::Required::new(
                "test:circular-entry.depth".into(),
                quiddity::dimensioning::Kind::Size {
                    feature: hole.support.feature.clone(),
                    role: "bore.depth".into(),
                    kind: quiddity::dimensioning::SizeKind::Length,
                },
                24.5,
                1,
                quiddity::dimensioning::Tolerance::General,
            );
            required.covers = vec![hole.support.feature.clone()];
            required
        },
        supports: vec![hole.support.clone()],
        groups: Default::default(),
        frame: input.frame,
        witnesses: None,
    };
    let mut features = Vec::new();
    let mut model = PartPmi::default();
    let kind = planned_depth_kind(
        &planned,
        &input,
        &loaded.part,
        &mut Features(&mut features),
        &mut model,
        &LengthUnit::Millimetre,
    )
    .unwrap();
    let DimensionKind::Location {
        from,
        to,
        kind: LocationKind::LinearDistance,
        ..
    } = kind
    else {
        panic!("straight depth");
    };
    let origin = input.frame.to_world(hole.support.at);
    let direction = sub(
        input.frame.to_world(std::array::from_fn(|k| {
            hole.support.at[k] + hole.direction[k]
        })),
        origin,
    );
    for (id, station) in [(from, 0.), (to, 24.5)] {
        let Feature::Items(anchors) = &features[id.0] else {
            panic!("physical endpoint");
        };
        assert!(!anchors.is_empty());
        for anchor in anchors {
            let point = match anchor {
                Anchor::Face(f) => match &loaded.part.faces[f.0].surface {
                    Surface::Plane { frame } => frame.origin,
                    _ => panic!("plane"),
                },
                Anchor::Edge(e) => match &loaded.part.edges[e.0].curve {
                    Curve::Circle { frame, .. } => frame.origin,
                    _ => panic!("circle"),
                },
                _ => panic!("actual geometry required"),
            };
            assert!((dot(sub(point, origin), direction) - station).abs() < 1e-7);
        }
    }
    assert!(model.geometry.is_empty());
}

#[test]
fn disjoint_coplanar_features_do_not_convey_each_others_dimensions() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/revisions/complex_counterbore.new.step.gz");
    let loaded = crate::part::load(&path, None).unwrap();
    let a = DepthPlane::of(&loaded.part, &[21]).unwrap();
    let b = DepthPlane::of(&loaded.part, &[22]).unwrap();
    assert!(haecceity::measure::coplanar(&a.plane, &b.plane));
    assert!(
        !a.same(&b),
        "different hole floors remain different physical carriers"
    );
    let group = DepthPlane::of(&loaded.part, &[21, 22]).unwrap();
    assert!(
        a.same(&group),
        "a witness within the depth's group is the same carrier"
    );
}

#[test]
fn equal_counterbores_at_opposite_ends_have_distinct_mouth_to_floor_depths() {
    use haecceity::{
        Part,
        brep::{Edge, Face, Loop, Solid},
        geom::{Curve, Frame, Surface},
    };
    let rings = [
        (20., 0.),
        (20., 40.),
        (13., 40.),
        (13., 33.),
        (5., 33.),
        (5., 7.),
        (13., 7.),
        (13., 0.),
    ];
    let frame = |z| Frame::new([0., 0., z], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]);
    let mut edges: Vec<_> = rings
        .iter()
        .enumerate()
        .map(|(i, &(radius, z))| {
            let curve = Curve::Circle {
                frame: frame(z),
                radius,
            };
            let point = curve.value(0.);
            let samples = (0..=32)
                .map(|j| curve.value(std::f64::consts::TAU * j as f64 / 32.))
                .collect();
            Edge::new(curve, point, point, (i, i), true, samples)
        })
        .collect();
    let mut faces = Vec::new();
    for (i, &(radius, z)) in rings.iter().enumerate() {
        let j = (i + 1) % rings.len();
        let (next_radius, next_z) = rings[j];
        let (surface, reversed, boundaries) = if radius == next_radius {
            let (bottom, top) = if z < next_z { (i, j) } else { (j, i) };
            let seam = edges.len();
            let (start, end) = (edges[bottom].start, edges[top].start);
            edges.push(Edge::new(
                Curve::Line {
                    origin: start,
                    dir: [0., 0., 1.],
                },
                start,
                end,
                (bottom, top),
                true,
                vec![start, end],
            ));
            (
                Surface::Cylinder {
                    frame: frame(0.),
                    radius,
                },
                z > next_z,
                vec![vec![
                    (bottom, z < next_z),
                    (seam, true),
                    (top, z > next_z),
                    (seam, false),
                ]],
            )
        } else {
            assert_eq!(z, next_z);
            (
                Surface::Plane { frame: frame(z) },
                radius < next_radius,
                vec![vec![(i, true)], vec![(j, false)]],
            )
        };
        faces.push({
            let mut face = Face::new(surface, boundaries.into_iter().map(Loop::new).collect());
            face.reversed = reversed;
            face.solid = Some(0);
            face
        });
    }
    let part = Part::new(faces, edges, vec![Solid::new((0..rings.len()).collect())]);
    let input = crate::dimensioning::input(&part).unwrap();
    let h = input
        .holes
        .iter()
        .find(|h| (h.diameter - 10.).abs() < 1e-8)
        .unwrap();
    // #169: equal diameter/depth steps at both mouths. quiddity publishes each step's depth
    // with its own stage and ends; each must stay on its own mouth's planes.
    use quiddity::dimensioning::{Kind, Required, SizeKind, Tolerance};
    let roles: Vec<_> = h
        .details
        .iter()
        .filter(|s| s.role.ends_with(".depth") && (s.nominal - 7.).abs() < 1e-8)
        .map(|s| s.role.clone())
        .collect();
    assert_eq!(roles.len(), 2, "{:?}", h.details);
    let mut all_faces = Vec::new();
    let mut spans = Vec::new();
    for role in roles {
        let plan = crate::dimensioning::Planned {
            required: {
                let mut required = Required::new(
                    format!("test:{role}"),
                    Kind::Size {
                        feature: h.support.feature.clone(),
                        role: role.clone(),
                        kind: SizeKind::Length,
                    },
                    7.,
                    1,
                    Tolerance::General,
                );
                required.covers = vec![h.support.feature.clone()];
                required
            },
            supports: vec![h.support.clone()],
            groups: Default::default(),
            frame: input.frame,
            witnesses: None,
        };
        let mut features = Vec::new();
        let kind = planned_depth_kind(
            &plan,
            &input,
            &part,
            &mut Features(&mut features),
            &mut PartPmi::default(),
            &LengthUnit::Millimetre,
        )
        .unwrap();
        let DimensionKind::Location {
            from,
            to,
            kind: LocationKind::LinearDistance,
            ..
        } = kind
        else {
            panic!("linear depth")
        };
        let mut supports = Vec::new();
        let mut span = Vec::new();
        for end in [from, to] {
            let Feature::Items(items) = &features[end.0] else {
                panic!("physical endpoint")
            };
            assert_eq!(items.len(), 1);
            let Anchor::Face(f) = items[0] else {
                panic!("plane endpoint")
            };
            let Surface::Plane { frame } = &part.faces[f.0].surface else {
                panic!("plane")
            };
            span.push(frame.origin[2]);
            supports.push(f.0);
        }
        spans.push(span);
        all_faces.push(supports);
    }
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(spans, [[0., 7.], [40., 33.]]);
    assert!(all_faces[0].iter().all(|f| !all_faces[1].contains(f)));
}

/// ADR P11 rule 2 is checked per feature AND kind: a requirement of another kind made on the
/// same faces (a runout on the pin's datum-A step) does not count for the answer's own kind (its
/// size, left to the general tolerance).
#[test]
fn an_approval_whose_own_kind_was_not_written_is_reported_beside_another_kind() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parts/pin.step");
    let loaded = crate::part::load(&path, None).unwrap();
    let mut answers = Map::new();
    answers.insert("diameter.fit:turned_steps:0".into(), Json::from("general"));
    let runout: Map<String, Json> = serde_json::from_value(serde_json::json!({
        "kind": "runout", "feature": "turned_steps:0", "faces": [0], "tolerance": 0.05,
        "datums": ["A"], "question": "diameter.runout:turned_steps:0",
    }))
    .unwrap();
    let planned = |req: &Map<String, Json>| {
        let mut intent = Intent::new(serde_json::to_value(&loaded.binding).unwrap());
        intent.datums =
            vec![serde_json::from_value(serde_json::json!({"letter": "A", "faces": [0]})).unwrap()];
        intent.requirements = vec![req.clone()];
        part_pmi(&loaded, &intent, &PartPmi::default(), Mode::Replace, &[])
            .unwrap()
            .0
    };
    let unwritten = unwritten_approvals(
        &loaded,
        &answers,
        std::slice::from_ref(&runout),
        &planned(&runout),
        &BTreeSet::new(),
        &[],
    );
    assert!(
        unwritten.contains("diameter.fit:turned_steps:0"),
        "{unwritten:?}"
    );
    // A size made on it does count.
    let size: Map<String, Json> = serde_json::from_value(serde_json::json!({
        "kind": "size", "feature": "turned_steps:0", "faces": [0], "nominal": 10.0, "upper": 0.1, "lower": -0.1,
    }))
    .unwrap();
    assert!(
        unwritten_approvals(
            &loaded,
            &answers,
            std::slice::from_ref(&size),
            &planned(&size),
            &BTreeSet::new(),
            &[],
        )
        .is_empty()
    );
}

/// The faces a planned depth on `hole` is measured from, as the plan gives them.
fn start_of(
    hole: &quiddity::dimensioning::Hole,
    required: &quiddity::dimensioning::Required,
) -> Vec<usize> {
    let quiddity::dimensioning::Kind::Size { role, .. } = &required.kind else {
        unreachable!()
    };
    hole.details
        .iter()
        .find(|d| &d.role == role)
        .map_or_else(|| hole.start.clone(), |d| d.start.clone())
}

/// New lengths are written in the file's unit by exact decimal division of the millimetre
/// value's Part 21 text: an exact quotient as is, else half-even at 1e-9 of the unit.
#[test]
fn lengths_divide_exactly_into_the_written_unit() {
    let inch = |x: f64| {
        written_decimal(x, &LengthUnit::Inch)
            .unwrap()
            .as_str()
            .to_string()
    };
    assert_eq!(inch(101.6), "4.");
    assert_eq!(inch(1.27), "0.05");
    assert_eq!(inch(25.4), "1.");
    assert_eq!(inch(0.0254), "0.001");
    // Float noise on an inch value: no exact quotient, so 1e-9 inch, which is 4.
    assert_eq!(inch(101.600_000_000_000_01), "4.");
    // A metric value: 0.39370078740157… rounds to nine places.
    assert_eq!(inch(10.), "0.393700787");
    assert_eq!(inch(-1.27), "-0.05");
    assert_eq!(inch(-10.), "-0.393700787");
    assert_eq!(inch(0.), "0.");
    // Half-even at the ninth place: 1.27e-8 mm is exactly 5e-10 in (exact, kept), and a value
    // a hair from it is rounded, never to "-0.".
    assert_eq!(inch(1.27e-8), "0.0000000005");
    assert_eq!(inch(-1e-12), "0.");
    assert_eq!(
        written_decimal(304.8, &LengthUnit::Foot).unwrap().as_str(),
        "1."
    );
    assert_eq!(
        written_decimal(25.4, &LengthUnit::Foot).unwrap().as_str(),
        "0.083333333"
    );
    assert_eq!(
        written_decimal(12.5, &LengthUnit::Centimetre)
            .unwrap()
            .as_str(),
        "1.25"
    );
    assert_eq!(
        written_decimal(12.5, &LengthUnit::Metre).unwrap().as_str(),
        "0.0125"
    );
    assert_eq!(
        written_decimal(0.0125, &LengthUnit::Micrometre)
            .unwrap()
            .as_str(),
        "12.5"
    );
    // Millimetres are the shortest REAL text, as before.
    assert_eq!(
        written_decimal(101.6, &LengthUnit::Millimetre)
            .unwrap()
            .as_str(),
        "101.6"
    );
    // An unnamed unit whose size is not a power of ten (3 mm) rounds as inch does; a
    // terminating quotient below the ninth place is kept whole.
    let three = LengthUnit::Other {
        name: "three".into(),
        metres: Decimal::parse("0.003").unwrap(),
    };
    assert_eq!(
        exact_quotient("0.0000000045", &three).unwrap(),
        "0.0000000015"
    );
    assert_eq!(exact_quotient("1.", &three).unwrap(), "0.333333333");
    assert_eq!(exact_quotient("2.", &three).unwrap(), "0.666666667");
}
