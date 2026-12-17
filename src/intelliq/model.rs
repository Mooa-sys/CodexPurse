//! The renderer only sees presentation data, never the demo controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Working,
    Waiting,
    Done,
    Failed,
    None,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Ready,
    Stale,
    Offline,
    SignedOut,
    Loading,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quota<'a> {
    Fresh(f64, &'a str),
    Old(f64, &'a str),
    Missing,
    Hidden,
}
#[derive(Clone, Copy)]
pub struct Data<'a> {
    pub quotas: [Quota<'a>; 2],
    pub health: Health,
    pub task: Task,
    pub title: &'a str,
    pub seen: bool,
}
impl Task {
    pub fn label(self) -> &'static str {
        match self {
            Self::Working => "工作中",
            Self::Waiting => "待确认",
            Self::Done => "本轮完成",
            Self::Failed => "执行失败",
            Self::None => "暂无任务信号",
        }
    }
    pub fn result(self) -> bool {
        matches!(self, Self::Failed | Self::Done)
    }
}
impl Health {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "未提供",
            Self::Stale => "数据过期",
            Self::Offline => "额度离线",
            Self::SignedOut => "未登录",
            Self::Loading => "正在获取额度",
        }
    }
}
impl Quota<'_> {
    pub fn percent(self) -> Option<f64> {
        if let Self::Fresh(v, _) = self {
            Some(v)
        } else {
            None
        }
    }
}
/// Reserve 0 and 100 for actual exhaustion and a full balance.
pub fn percentage(value: f64) -> String {
    if value > 0. && value < 1. {
        "<1".into()
    } else if value > 99. && value < 100. {
        ">99".into()
    } else {
        format!("{value:.0}")
    }
}
impl Data<'_> {
    pub fn switchable(&self) -> bool {
        self.quotas.iter().all(|q| q.percent().is_some())
    }
    pub fn compact_index(&self, weekly: bool) -> usize {
        self.quotas
            .iter()
            .position(|q| q.percent() == Some(0.))
            .unwrap_or_else(|| self.selected(weekly))
    }
    pub fn selected(&self, weekly: bool) -> usize {
        if self.quotas[0] == Quota::Hidden {
            return 1;
        }
        usize::from(
            (weekly || self.quotas[0].percent().is_none()) && self.quotas[1].percent().is_some(),
        )
    }
    pub fn history(&self) -> Option<(&str, String)> {
        match self.quotas {
            [Quota::Old(a, at), Quota::Old(b, _)] => Some((
                at,
                format!(
                    "上次    5 小时剩余 {}%     ·     周剩余 {}%",
                    percentage(a),
                    percentage(b)
                ),
            )),
            [Quota::Old(a, at), _] => Some((at, format!("上次    5 小时剩余 {}%", percentage(a)))),
            [_, Quota::Old(b, at)] => Some((at, format!("上次    周剩余 {}%", percentage(b)))),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Target {
    #[default]
    Nothing,
    Widget,
    Refresh,
    Settings,
    Flip,
    Return,
    Back,
    Theme(u8),
    Reduce,
    Home,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Style {
    pub light: bool,
    pub reduced: bool,
    pub system_reduced: bool,
    pub theme: u8,
    pub hover: Target,
    pub press: Target,
    pub focus: Target,
    pub settings: bool,
    pub time: f32,
    pub turn: f32,
    pub refresh: f32,
    pub notice: &'static str,
}
impl Style {
    pub fn still(&self) -> bool {
        self.reduced || self.system_reduced
    }
    pub fn time(&self) -> f32 {
        if self.still() {
            0.
        } else {
            self.time
        }
    }
}
