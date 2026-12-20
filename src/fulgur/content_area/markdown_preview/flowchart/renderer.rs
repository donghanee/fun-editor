//! Bounded, offline Mermaid rendering for the native Markdown preview.

use gpui_kit::{
    DevicePixels, ParsedSvg, Pixels, RenderImage, Size, SvgRenderer, SvgSize, px, size,
};
use merman::{
    DetectorRegistry, MermaidEngine, OperationControl, ParseOptions, RenderOutput, RenderRequest,
    Renderer, SourcePresentationConfig, SvgEnvironment, SvgRequest, model::runtime::RuntimePolicy,
    svg::RenderResourcePolicy,
};
use std::sync::{Arc, LazyLock};

const MAX_SOURCE_BYTES: usize = 32 * 1024;
const MAX_DIAGRAM_EXTENT: f32 = 16_384.0;
const MAX_PREVIEW_BITMAP_EXTENT: f32 = 4096.0;
const MAX_PREVIEW_BITMAP_PIXELS: f32 = 4_000_000.0;

pub(super) fn detect_chart(source: &str) -> Option<&'static str> {
    static DETECTORS: LazyLock<DetectorRegistry> =
        LazyLock::new(DetectorRegistry::pinned_mermaid_baseline);
    if source.len() > MAX_SOURCE_BYTES {
        return None;
    }
    DETECTORS
        .detect_type(source, &mut SourcePresentationConfig::empty_object())
        .ok()
}

pub(super) struct Chart {
    pub(super) tree: Arc<ParsedSvg>,
    pub(super) image: Arc<RenderImage>,
    pub(super) size: Size<Pixels>,
}

pub(super) fn render_chart(
    source: &str,
    dark: bool,
    control: &OperationControl,
    rasterizer: &SvgRenderer,
) -> Option<Chart> {
    let mut config = SourcePresentationConfig::empty_object();
    config.set_value("theme", if dark { "dark" } else { "default" }.into());
    // Keep long messages from pushing participants too far apart in the reader.
    config.set_value("sequence", serde_json::json!({ "wrap": true }));
    // Gantt date formats can omit the year, and the today marker uses local time.
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let clock = RuntimePolicy::deterministic()
        .with_fixed_unix_millis(i64::try_from(now.unix_timestamp_nanos() / 1_000_000).ok()?);
    let runtime = clock
        .clone()
        .try_with_fixed_local_offset_minutes(i32::from(now.offset().whole_minutes()))
        .unwrap_or(clock);
    let renderer = Renderer::new()
        .with_presentation_engine(MermaidEngine::new().with_site_config(config))
        .with_runtime_policy(runtime)
        .with_parse_options(ParseOptions::strict());
    let request = SvgRequest {
        environment: SvgEnvironment::deterministic()
            .with_resource_policy(RenderResourcePolicy::constrained()),
        ..SvgRequest::default()
    };
    let RenderOutput::Document(Some(document)) = renderer
        .render(RenderRequest::document(source, control.clone(), request))
        .ok()?
    else {
        return None;
    };
    // The native document target resolves only internal fragments or inline data.
    // Diagrams in the editor need no embedded raster resources.
    if document
        .sealed_svg()
        .resource_closure()
        .inline_data_resource_count()
        != 0
    {
        return None;
    }
    let svg = document.svg();
    let xml = roxmltree::Document::parse(svg).ok()?;
    let Some(view_box) = xml.root_element().attribute("viewBox") else {
        // Some Mermaid outputs, such as `info`, omit a viewBox. Let the
        // rasterizer infer the aspect ratio at a bounded width.
        control.checkpoint().ok()?;
        let tree = rasterizer.parse_svg(svg.as_bytes()).ok()?;
        let image = rasterizer
            .render_parsed(
                &tree,
                SvgSize::Size(size(DevicePixels(448), DevicePixels(448))),
            )
            .ok()?;
        return Some(Chart {
            tree: Arc::new(tree),
            size: image.size(0).to_pixels(2.0),
            image,
        });
    };
    let mut dimensions = view_box.split_ascii_whitespace().skip(2);
    let width: f32 = dimensions.next()?.parse().ok()?;
    let height: f32 = dimensions.next()?.parse().ok()?;
    if !(1.0..=MAX_DIAGRAM_EXTENT).contains(&width) || !(1.0..=MAX_DIAGRAM_EXTENT).contains(&height)
    {
        return None;
    }
    let size = size(px(width), px(height));
    // Keep long timelines and sequences drawable while bounding each bitmap.
    let scale = 2.0_f32
        .min((MAX_PREVIEW_BITMAP_PIXELS / (width * height)).sqrt())
        .min(MAX_PREVIEW_BITMAP_EXTENT / width.max(height));
    control.checkpoint().ok()?;
    let tree = rasterizer.parse_svg(svg.as_bytes()).ok()?;
    control.checkpoint().ok()?;
    let mut target = size.to_device_pixels(scale);
    target.width.0 = target.width.0.max(1);
    target.height.0 = target.height.0.max(1);
    let image = rasterizer
        .render_parsed(&tree, SvgSize::ExactSize(target))
        .ok()?;
    Some(Chart {
        tree: Arc::new(tree),
        image,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mermaid_families_produce_native_bitmaps() {
        let rasterizer = SvgRenderer::new(Arc::new(()));
        let sources = [
            "agentflow-beta\nA[Request] --> B[Result]",
            "architecture-beta\nservice web(server)[Web]\nservice db(database)[DB]\nweb:R --> L:db",
            "block-beta\nA --> B",
            "C4Context\nPerson(user, \"User\")\nSystem(app, \"App\")\nRel(user, app, \"Uses\")",
            "classDiagram\nClient <|-- App",
            "cynefin-beta\nclear\n  \"Runbook\"\ncomplex\n  \"Retrospective\"\nclear --> complex : \"Probe\"",
            "erDiagram\nCUSTOMER ||--o{ ORDER : places",
            "eventmodeling\ntf 01 ui Shop.Cart\ntf 02 cmd Ordering.AddItem ->> 01",
            "flowchart LR\nA[접수] --> B[처리]",
            "---\nconfig:\n  layout: elk\n---\nflowchart LR\nA --> B",
            "gantt\ndateFormat YYYY-MM-DD\nsection Work\nBuild :2026-12-01, 4d",
            "gitGraph\ncommit\nbranch feature\ncommit\ncheckout main\nmerge feature",
            "info\nshowInfo",
            "ishikawa-beta\n  Blurry Photo\n  Camera\n    Bad focus",
            "journey\ntitle Onboarding\nsection Start\nSign in: 5: User",
            "kanban\ntodo[To Do]\n  t1[Spec]\ndoing[In Progress]\n  t2[Build]",
            "mindmap\n  root((Root))\n    First\n    Second",
            "packet\n0-7: \"Version\"\n8-15: \"Length\"",
            "pie\n\"Pass\" : 8\n\"Retry\" : 2",
            "quadrantChart\nx-axis Low --> High\ny-axis Rare --> Often\nTask: [0.5, 0.6]",
            "radar-beta\naxis Speed, Quality, Cost\ncurve Alpha {3,4,2}",
            "railroad-beta\nrule = terminal(\"a\") ;",
            "railroad-abnf-beta\nrule = %x41 ;",
            "railroad-ebnf-beta\nrule ::= \"a\" ;",
            "railroad-peg-beta\nrule <- \"a\" ;",
            "requirementDiagram\nrequirement req {\n id: 1\n text: Login\n risk: high\n}\nelement app {\n type: system\n}\napp - satisfies -> req",
            "sankey-beta\nA,B,10\nA,C,5",
            "sequenceDiagram\nApp->>Site: 질문 전송\nSite-->>App: 접수 완료",
            "stateDiagram-v2\n[*] --> Idle\nIdle --> Running",
            "swimlane-beta LR\nsubgraph Customer\n  A[Request]\nend\nsubgraph Support\n  B[Respond]\nend\nA --> B",
            "timeline\n2025 : Plan\n2026 : Build",
            "treeView-beta\n  \"packages\"\n    \"app\"",
            "treemap-beta\n\"Root\"\n  \"First\": 30\n  \"Second\": 10",
            "usecase-beta\nactor Customer(\"Customer\")\nCheckout(\"Place order\")\nCustomer --> Checkout",
            "venn-beta\nset A[\"Set A\"]:10\nset B[\"Set B\"]:8\nunion A,B[\"Shared\"]:3",
            "wardley-beta\nanchor Business [0.95, 0.6]\ncomponent App [0.5, 0.6]\nBusiness -> App",
            "xychart-beta\nx-axis [Mon, Tue]\ny-axis 0 --> 10\nbar [4, 8]",
            "zenuml\nAlice->Bob: Login\nBob-->Alice: Ack",
        ];
        let mut failures = Vec::new();
        for source in sources {
            let family = detect_chart(source).unwrap_or_else(|| panic!("undetected: {source}"));
            for dark in [false, true] {
                let painted = render_chart(source, dark, &OperationControl::new(), &rasterizer)
                    .is_some_and(|chart| {
                        chart
                            .image
                            .as_bytes(0)
                            .unwrap()
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|p| p[3] != 0)
                    });
                if !painted {
                    failures.push(format!("{family}, dark={dark}: {source}"));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    }

    #[test]
    fn long_sequence_uses_a_bounded_bitmap() {
        let mut source = String::from("sequenceDiagram\n");
        source.push_str(&"App->>Site: Status update\n".repeat(120));
        let chart = render_chart(
            &source,
            true,
            &OperationControl::new(),
            &SvgRenderer::new(Arc::new(())),
        )
        .unwrap();
        assert!(chart.size.height > px(4096.));
        assert!(chart.image.size(0).height.0 <= 4096);
    }
}
