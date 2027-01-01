//! 変数の環境 (名前と値の組. 外側の環境をたどる).
//!
//! 名前付き `let`, `letrec`, 内側の `define` は, 環境と手続き ([`Lambda`](crate::value::Lambda))
//! が互いを指す輪を作り, 参照の数では放せません. そのため, 一番外側の環境は, 手続きが捕まえた環境を覚え
//! ([`Registry`]), 評価を終えるたびに, 一番外側からたどれない環境の変数を消して, 輪を切ります ([`Env::collect`]).
//! 手続きが捕まえない環境は, 輪を作らないので, 覚えません (呼び出しごとの手間を減らすため).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, Weak};

use crate::fasthash::NameMap;
use crate::sync::LockExt;
use crate::value::Value;

/// 環境. 複製しても同じ環境を指します.
#[derive(Clone)]
pub struct Env(Arc<Mutex<Frame>>);

/// 1 段の変数を並べて持つ数の限り. これより多ければ, 表で引く.
pub const FEW_VARS: usize = 8;

/// 1 段の変数 (名前と値). 手続きの呼び出しごとに作るので, 少ないうちは表を作らず, 並べて持つ.
#[derive(Default)]
struct Vars {
    /// 変数 (作った順).
    items: Vec<(Arc<str>, Value)>,
    /// 名前から, `items` の中の番号を引く表 ([`FEW_VARS`] より多いときだけ).
    index: NameMap<Arc<str>, usize>,
}

impl Vars {
    /// 変数の, `items` の中の番号.
    fn position(&self, name: &str) -> Option<usize> {
        if self.items.len() > FEW_VARS {
            return self.index.get(name).copied();
        }
        self.items.iter().position(|(known, _)| &**known == name)
    }

    /// 変数を作ります (あれば値を変えます).
    fn insert(&mut self, name: &Arc<str>, value: Value) {
        if let Some(at) = self.position(name) {
            self.items[at].1 = value;
            return;
        }
        self.items.push((name.clone(), value));
        // 限りを越えたときに, それまでの分も表に入れる
        match self.items.len() {
            n if n <= FEW_VARS => {}
            n if n == FEW_VARS + 1 => {
                let names = self.items.iter().enumerate();
                self.index = names.map(|(at, (name, _))| (name.clone(), at)).collect();
            }
            n => {
                self.index.insert(name.clone(), n - 1);
            }
        }
    }
}

impl Default for Env {
    fn default() -> Self {
        Env(Arc::new(Mutex::new(Frame {
            vars: Vars::default(),
            outer: Outer::Root(Arc::default()),
        })))
    }
}

/// 環境の外側.
enum Outer {
    /// 一番外側の環境. 手続きが捕まえた環境を覚える.
    Root(Arc<Mutex<Registry>>),
    /// 外側の環境と, この環境を手続きが捕まえたか (捕まえたら, 一番外側の環境が覚えている).
    Inside(Env, bool),
}

/// 環境の中身 (1 段分).
struct Frame {
    /// この段の変数 (名前と値).
    vars: Vars,
    /// 外側.
    outer: Outer,
}

/// 手続きが捕まえた環境 (放したものは, ときどき除く).
#[derive(Default)]
struct Registry {
    /// 捕まえた環境 (放したかもしれない).
    frames: Vec<Weak<Mutex<Frame>>>,
    /// `frames` の始めの, 前の掃除で残した環境の数 (この後ろに, その後に捕まえた環境が並ぶ).
    settled: usize,
    /// 放した環境を除く, 覚えている数 (覚えている数に合わせて, 倍にしていく).
    prune_at: usize,
}

impl Registry {
    /// 放した環境を除きます.
    fn prune(&mut self) {
        let alive = |frame: &Weak<Mutex<Frame>>| frame.strong_count() > 0;
        self.settled = self.frames[..self.settled]
            .iter()
            .filter(|frame| alive(frame))
            .count();
        self.frames.retain(alive);
    }
}

/// 放した環境を除く, 覚えている数の始め.
pub const PRUNE_AT: usize = 1024;

impl Env {
    /// 外側のない環境を作ります.
    ///
    /// # Returns
    ///
    /// 環境.
    pub fn new() -> Self {
        Self::default()
    }

    /// この環境を外側にする, 新しい環境を作ります.
    ///
    /// # Returns
    ///
    /// 環境.
    pub fn child(&self) -> Self {
        Env(Arc::new(Mutex::new(Frame {
            vars: Vars::default(),
            outer: Outer::Inside(self.clone(), false),
        })))
    }

    /// 手続き (`lambda`) に, この環境を捕まえさせます. 輪を作れるようになるので, 外側の環境と共に,
    /// 一番外側の環境に覚えさせます.
    ///
    /// # Returns
    ///
    /// 環境.
    pub fn capture(&self) -> Self {
        let mut captured = Vec::new();
        let mut current = self.clone();
        // 覚えている環境の外側は, 覚えている
        loop {
            let parent = {
                let mut frame = current.0.lock_recover();
                match &mut frame.outer {
                    Outer::Inside(parent, captured) if !*captured => {
                        *captured = true;
                        parent.clone()
                    }
                    _ => break,
                }
            };
            captured.push(Arc::downgrade(&current.0));
            current = parent;
        }
        if !captured.is_empty() {
            let registry = current.registry();
            let mut registry = registry.lock_recover();
            // 放した環境は, 覚えている数が倍になるたびに除く (長い評価でも増え続けないように)
            if registry.frames.len() >= registry.prune_at.max(PRUNE_AT) {
                registry.prune();
                registry.prune_at = registry.frames.len() * 2;
            }
            registry.frames.extend(captured);
        }
        self.clone()
    }

    /// 一番外側の環境の, 手続きが捕まえた環境の記録.
    fn registry(&self) -> Arc<Mutex<Registry>> {
        match &self.0.lock_recover().outer {
            Outer::Root(registry) => registry.clone(),
            Outer::Inside(parent, _) => parent.registry(),
        }
    }

    /// この環境 (一番外側の環境) からたどれない, その下に作った環境の変数を消して, 環境と手続きの輪を切ります.
    /// 評価を終えたときに呼びます (評価のあいだは, 評価器だけが持つ環境があるため).
    ///
    /// 前の掃除の後に捕まえた環境が残っていなければ, たどりません. 前に残した環境が, たどれなくなっていても,
    /// 次にたどるときまで放さない (新しく残る環境が無いので, 増えはしない).
    pub fn collect(&self) {
        let registry = self.registry();
        {
            // 前の掃除の後に捕まえた環境が残っていなければ, 新しい輪は無い (キーを打つたびに, 全ての変数をたどらない)
            let mut registry = registry.lock_recover();
            let settled = registry.settled;
            let new = &registry.frames[settled..];
            if new.iter().all(|frame| frame.strong_count() == 0) {
                registry.frames.truncate(settled);
                return;
            }
        }
        // 一番外側から, 変数の値 (手続きの環境と, リストの中) と, 外側の環境をたどる
        let mut reached: HashSet<*const Mutex<Frame>> = HashSet::new();
        let mut pending = vec![self.clone()];
        while let Some(env) = pending.pop() {
            if !reached.insert(Arc::as_ptr(&env.0)) {
                continue;
            }
            let frame = env.0.lock_recover();
            for (_, value) in &frame.vars.items {
                push_envs(value, &mut pending);
            }
            if let Outer::Inside(parent, _) = &frame.outer {
                pending.push(parent.clone());
            }
        }
        let frames = {
            let mut registry = registry.lock_recover();
            registry.settled = 0;
            std::mem::take(&mut registry.frames)
        };
        let mut kept = Vec::new();
        for weak in frames {
            let Some(frame) = weak.upgrade() else {
                continue;
            };
            if reached.contains(&Arc::as_ptr(&frame)) {
                kept.push(weak);
            } else {
                // 消した値は, 環境のロックを外してから放す (放す環境が, ロックを取るため)
                let vars = std::mem::take(&mut frame.lock_recover().vars);
                drop(vars);
            }
        }
        let mut registry = registry.lock_recover();
        registry.prune_at = kept.len() * 2;
        registry.settled = kept.len();
        registry.frames = kept;
    }

    /// 手続きが捕まえて, まだ放していない環境の数を返します.
    ///
    /// # Returns
    ///
    /// 環境の数.
    pub fn live_frames(&self) -> usize {
        let registry = self.registry();
        let registry = registry.lock_recover();
        registry
            .frames
            .iter()
            .filter(|frame| frame.strong_count() > 0)
            .count()
    }

    /// 一番外側の環境が覚えている環境の数 (放した環境も掃除するまでは数える).
    pub fn registered_frames(&self) -> usize {
        let registry = self.registry();
        let registry = registry.lock_recover();
        registry.frames.len()
    }

    /// この環境が, まだ放されていなければ `true` を返す関数を返します (環境を持たずに, 解放を確かめる).
    pub fn alive_probe(&self) -> impl Fn() -> bool {
        let weak = Arc::downgrade(&self.0);
        move || weak.strong_count() > 0
    }

    /// 変数の値を, 外側へたどって探します.
    ///
    /// # Arguments
    ///
    /// * `name` - 変数の名前.
    ///
    /// # Returns
    ///
    /// 値. なければ `None`.
    pub fn get(&self, name: &str) -> Option<Value> {
        let frame = self.0.lock_recover();
        match frame.vars.position(name) {
            Some(at) => Some(frame.vars.items[at].1.clone()),
            None => match &frame.outer {
                Outer::Root(_) => None,
                Outer::Inside(parent, _) => parent.get(name),
            },
        }
    }

    /// この段の変数の名前を返します (外側の環境は, たどらない).
    ///
    /// # Returns
    ///
    /// 名前 (名前の順).
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = {
            let frame = self.0.lock_recover();
            let items = frame.vars.items.iter();
            items.map(|(name, _)| name.to_string()).collect()
        };
        names.sort();
        names
    }

    /// 同じ環境か (複製したものも同じ環境).
    ///
    /// # Arguments
    ///
    /// * `other` - 比べる環境.
    ///
    /// # Returns
    ///
    /// 同じ環境なら `true`.
    pub fn same(&self, other: &Env) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// この環境に, 変数を作ります (あれば値を変えます).
    ///
    /// # Arguments
    ///
    /// * `name` - 変数の名前.
    /// * `value` - 値.
    pub fn define(&self, name: &str, value: Value) {
        self.define_name(&name.into(), value);
    }

    /// [`Env::define`] と同じに, 変数を作ります. 名前の文字を写さない (手続きの引数は, 呼ぶたびに作るため).
    pub(crate) fn define_name(&self, name: &Arc<str>, value: Value) {
        self.0.lock_recover().vars.insert(name, value);
    }

    /// 変数の値を変えます (外側へたどって探す).
    ///
    /// # Arguments
    ///
    /// * `name` - 変数の名前.
    /// * `value` - 値.
    ///
    /// # Returns
    ///
    /// 変数があれば `true`.
    pub fn set(&self, name: &str, value: Value) -> bool {
        let mut frame = self.0.lock_recover();
        if let Some(at) = frame.vars.position(name) {
            frame.vars.items[at].1 = value;
            return true;
        }
        match &frame.outer {
            Outer::Root(_) => false,
            Outer::Inside(parent, _) => parent.set(name, value),
        }
    }
}

/// 値から指す環境 (手続きの環境と, リストの中の手続きの環境) を, 加えます.
///
/// # Arguments
///
/// * `value` - 値.
/// * `envs` - 環境を加える先.
fn push_envs(value: &Value, envs: &mut Vec<Env>) {
    match value {
        Value::Lambda(lambda) => envs.push(lambda.env.clone()),
        Value::Pair(_) => {
            let mut rest = value;
            while let Value::Pair(pair) = rest {
                push_envs(&pair.car, envs);
                rest = &pair.cdr;
            }
            push_envs(rest, envs);
        }
        Value::List(items) => {
            for item in items.iter() {
                push_envs(item, envs);
            }
        }
        _ => {}
    }
}
