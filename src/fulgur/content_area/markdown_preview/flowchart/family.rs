//! Names and reading sizes for each detected Mermaid diagram family.
use crate::fulgur::i18n::{self, tr};

/// A Mermaid diagram family, from the type ID its source was detected as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Family(&'static str);

/// English noun used mid-sentence, English title, and Korean name.
struct Names {
    noun: &'static str,
    title: &'static str,
    korean: &'static str,
}

const fn names(noun: &'static str, title: &'static str, korean: &'static str) -> Names {
    Names {
        noun,
        title,
        korean,
    }
}

impl Family {
    pub(super) fn new(id: &'static str) -> Self {
        Self(id)
    }

    fn names(self) -> Names {
        match self.0 {
            "flowchart" | "flowchart-v2" | "flowchart-elk" => {
                names("flowchart", "Flowchart", "순서도")
            }
            "sequence" | "zenuml" => {
                names("sequence diagram", "Sequence diagram", "시퀀스 다이어그램")
            }
            "gantt" => names("Gantt chart", "Gantt chart", "간트 차트"),
            "timeline" => names("timeline", "Timeline", "타임라인"),
            "kanban" => names("kanban board", "Kanban board", "칸반 보드"),
            "journey" => names("user journey", "User journey", "사용자 여정"),
            "gitGraph" => names("Git graph", "Git graph", "Git 그래프"),
            "pie" => names("pie chart", "Pie chart", "원형 차트"),
            "radar" => names("radar chart", "Radar chart", "방사형 차트"),
            "quadrantChart" => names("quadrant chart", "Quadrant chart", "사분면 차트"),
            "xychart" => names("XY chart", "XY chart", "XY 차트"),
            "packet" => names("packet diagram", "Packet diagram", "패킷 다이어그램"),
            "state" | "stateDiagram" => names("state diagram", "State diagram", "상태 다이어그램"),
            "class" | "classDiagram" => {
                names("class diagram", "Class diagram", "클래스 다이어그램")
            }
            "er" | "erDiagram" => names("ER diagram", "ER diagram", "ER 다이어그램"),
            "mindmap" => names("mind map", "Mind map", "마인드맵"),
            "requirement" => names(
                "requirement diagram",
                "Requirement diagram",
                "요구사항 다이어그램",
            ),
            "architecture" => names(
                "architecture diagram",
                "Architecture diagram",
                "아키텍처 다이어그램",
            ),
            "block" => names("block diagram", "Block diagram", "블록 다이어그램"),
            "sankey" => names("Sankey diagram", "Sankey diagram", "생키 다이어그램"),
            "treemap" => names("treemap", "Treemap", "트리맵"),
            "c4" => names("C4 diagram", "C4 diagram", "C4 다이어그램"),
            _ => names("diagram", "Diagram", "다이어그램"),
        }
    }

    /// Title for the enlarged view.
    pub(super) fn title(self) -> &'static str {
        let names = self.names();
        tr(names.title, names.korean)
    }

    pub(super) fn drawing(self) -> String {
        let Names { noun, korean, .. } = self.names();
        i18n::format(
            format_args!("Drawing {noun}…"),
            format_args!("{korean}{} 그리는 중…", object_particle(korean)),
        )
    }

    pub(super) fn failed(self) -> String {
        let Names { noun, korean, .. } = self.names();
        i18n::format(
            format_args!("Could not draw this {noun}"),
            format_args!("이 {korean}{} 그릴 수 없습니다", object_particle(korean)),
        )
    }

    pub(super) fn enlarge(self) -> String {
        let Names { noun, korean, .. } = self.names();
        i18n::format(
            format_args!("Enlarge {noun}"),
            format_args!("{korean} 크게 보기"),
        )
    }

    pub(super) fn copy_source(self) -> String {
        let Names { noun, korean, .. } = self.names();
        i18n::format(
            format_args!("Copy {noun} source"),
            format_args!("{korean} 원문 복사"),
        )
    }

    /// The smallest inline scale at which this family's labels stay readable.
    ///
    /// Sequences, schedules and boards put many small labels side by side, so
    /// fitting them to a narrow column shrinks the text past reading size. They
    /// stop shrinking here and scroll sideways instead. Other families, such as
    /// flowcharts, return `None` and always shrink to fit the column.
    pub(super) fn min_inline_scale(self) -> Option<f32> {
        match self.0 {
            "sequence" | "zenuml" | "timeline" | "kanban" | "journey" | "gitGraph" => Some(0.75),
            "packet" => Some(0.8),
            // Gantt task labels are already drawn smaller than body text.
            "gantt" => Some(0.85),
            _ => None,
        }
    }

    /// Whether the enlarged view opens at reading size rather than fit.
    pub(super) fn opens_at_reading_size(self) -> bool {
        self.min_inline_scale().is_some()
    }
}

/// `을` after a final consonant, otherwise `를`.
fn object_particle(word: &str) -> &'static str {
    match word.chars().next_back().map(u32::from) {
        Some(c @ 0xAC00..=0xD7A3) if (c - 0xAC00) % 28 != 0 => "을",
        _ => "를",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn korean_object_particle_follows_the_final_syllable() {
        assert_eq!(object_particle("순서도"), "를");
        assert_eq!(object_particle("시퀀스 다이어그램"), "을");
        assert_eq!(object_particle("타임라인"), "을");
        assert_eq!(object_particle("간트 차트"), "를");
    }

    #[test]
    fn dense_families_keep_a_readable_inline_scale() {
        for id in ["sequence", "gantt", "timeline", "kanban"] {
            assert!(Family::new(id).min_inline_scale().is_some(), "{id}");
            assert!(Family::new(id).opens_at_reading_size(), "{id}");
        }
        for id in ["flowchart", "flowchart-v2", "pie", "classDiagram"] {
            assert_eq!(Family::new(id).min_inline_scale(), None, "{id}");
        }
    }
}
