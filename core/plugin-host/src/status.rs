//! The status board: short values each plugin publishes for the others in the same client.
//!
//! A plugin **publishes** a value under a key of its own (`status.publish`), or withdraws it; the
//! others **read** it, or **subscribe** to the plugin and hear each change as a `status.changed`
//! event. The changes of one frame are gathered and handed out at the next, once for each key with
//! its value at the end of the frame (a key changed and changed back is not heard at all), so two
//! plugins answering each other's changes cannot run on within one frame. A plugin's values are withdrawn when it stops, and its subscribers hear each one go.
//!
//! What a status is for is a state that changes over time (what a macro is doing now), which a
//! service would answer only when asked: [`crate::services`] carries requests.

use std::collections::{BTreeMap, BTreeSet};

use dereth_plugin_api::Value;

/// The event a subscriber hears each change by.
pub use dereth_plugin_api::schema::events::STATUS_CHANGED;

/// The longest key, in bytes.
pub const MAX_KEY: usize = 64;
/// The most bytes of JSON one value may be.
pub const MAX_VALUE: usize = 1024;
/// The most keys one plugin may publish at once.
pub const MAX_KEYS: usize = 64;
/// The most plugins one plugin may subscribe to.
pub const MAX_SUBSCRIPTIONS: usize = 64;

/// Why the board refused a plugin's request: each answers the plugin with its word first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The key is empty, or holds something but letters, digits, `_`, `-` and `.`.
    BadKey,
    /// The key is longer than [`MAX_KEY`].
    KeyTooLong,
    /// The value holds bytes.
    BadValue,
    /// The value is more than [`MAX_VALUE`] bytes of JSON.
    ValueTooLarge,
    /// The plugin publishes [`MAX_KEYS`] keys already.
    TooManyKeys,
    /// The plugin subscribes to [`MAX_SUBSCRIPTIONS`] plugins already.
    TooManySubscriptions,
    /// A plugin does not subscribe to itself.
    OwnStatus,
}

impl Refusal {
    /// The word the refusal is named by.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::BadKey => "bad_key",
            Self::KeyTooLong => "key_too_long",
            Self::BadValue => "bad_value",
            Self::ValueTooLarge => "value_too_large",
            Self::TooManyKeys => "too_many_keys",
            Self::TooManySubscriptions => "too_many_subscriptions",
            Self::OwnStatus => "own_status",
        }
    }

    /// What the plugin is told: the word, then why.
    #[must_use]
    pub fn text(self) -> String {
        let why = match self {
            Self::BadKey => "a key is letters, digits, _, - and .".to_owned(),
            Self::KeyTooLong => format!("a key is at most {MAX_KEY} bytes"),
            Self::BadValue => "a value is a plain value, without bytes".to_owned(),
            Self::ValueTooLarge => format!("a value is at most {MAX_VALUE} bytes as JSON"),
            Self::TooManyKeys => format!("a plugin publishes at most {MAX_KEYS} keys"),
            Self::TooManySubscriptions => {
                format!("a plugin subscribes to at most {MAX_SUBSCRIPTIONS} plugins")
            }
            Self::OwnStatus => "a plugin does not subscribe to its own status".to_owned(),
        };
        format!("{}: {why}", self.word())
    }
}

/// One change handed out: the plugin that publishes the key, the key, and its value (`Nil` when
/// it was withdrawn).
pub type Change = (String, String, Value);

/// Every plugin's published values and subscriptions, and the changes waiting to be heard.
#[derive(Debug, Default)]
pub struct Board {
    /// Each plugin's values, by key.
    values: BTreeMap<String, BTreeMap<String, Value>>,
    /// The plugins each plugin subscribes to.
    subscriptions: BTreeMap<String, BTreeSet<String>>,
    /// The keys changed this frame, each with its value before the frame's first change of it.
    changing: BTreeMap<(String, String), Option<Value>>,
    /// The changes of the frame before, to be heard this frame.
    due: Vec<Change>,
}

fn check_key(key: &str) -> Result<(), Refusal> {
    if key.len() > MAX_KEY {
        return Err(Refusal::KeyTooLong);
    }
    if key.is_empty()
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
    {
        return Err(Refusal::BadKey);
    }
    Ok(())
}

fn holds_bytes(v: &Value) -> bool {
    match v {
        Value::Bytes(_) => true,
        Value::List(l) => l.iter().any(holds_bytes),
        Value::Map(m) => m.values().any(holds_bytes),
        _ => false,
    }
}

impl Board {
    /// Plugin `plugin` publishes `value` under `key`, or withdraws it with `Nil`.
    ///
    /// # Errors
    /// The key or the value is not one a plugin may publish, or the plugin publishes as many keys
    /// as it may.
    pub fn publish(&mut self, plugin: &str, key: &str, value: Value) -> Result<(), Refusal> {
        check_key(key)?;
        let mine = self.values.get(plugin);
        let before = mine.and_then(|m| m.get(key)).cloned();
        if value.is_nil() {
            if before.is_some() {
                self.mark(plugin, key, before);
                if let Some(m) = self.values.get_mut(plugin) {
                    m.remove(key);
                    if m.is_empty() {
                        self.values.remove(plugin);
                    }
                }
            }
            return Ok(());
        }
        if holds_bytes(&value) {
            return Err(Refusal::BadValue);
        }
        if value.to_json().len() > MAX_VALUE {
            return Err(Refusal::ValueTooLarge);
        }
        if before.is_none() && mine.is_some_and(|m| m.len() >= MAX_KEYS) {
            return Err(Refusal::TooManyKeys);
        }
        if before.as_ref() == Some(&value) {
            return Ok(());
        }
        self.mark(plugin, key, before);
        self.values
            .entry(plugin.to_owned())
            .or_default()
            .insert(key.to_owned(), value);
        Ok(())
    }

    /// Note a change of `plugin`'s `key` this frame, keeping its value before the frame's first.
    fn mark(&mut self, plugin: &str, key: &str, before: Option<Value>) {
        self.changing
            .entry((plugin.to_owned(), key.to_owned()))
            .or_insert(before);
    }

    /// The value `plugin` publishes under `key`.
    #[must_use]
    pub fn read(&self, plugin: &str, key: &str) -> Option<&Value> {
        self.values.get(plugin).and_then(|m| m.get(key))
    }

    /// Every value `plugin` publishes, as a map by key.
    #[must_use]
    pub fn read_all(&self, plugin: &str) -> Value {
        Value::Map(self.values.get(plugin).cloned().unwrap_or_default())
    }

    /// `subscriber` hears `plugin`'s changes from now on.
    ///
    /// # Errors
    /// It is the subscriber itself, or the subscriber subscribes to as many plugins as it may.
    pub fn subscribe(&mut self, subscriber: &str, plugin: &str) -> Result<(), Refusal> {
        if subscriber == plugin {
            return Err(Refusal::OwnStatus);
        }
        let subs = self.subscriptions.entry(subscriber.to_owned()).or_default();
        if !subs.contains(plugin) && subs.len() >= MAX_SUBSCRIPTIONS {
            return Err(Refusal::TooManySubscriptions);
        }
        subs.insert(plugin.to_owned());
        Ok(())
    }

    /// `subscriber` stops hearing `plugin`'s changes.
    pub fn unsubscribe(&mut self, subscriber: &str, plugin: &str) {
        if let Some(subs) = self.subscriptions.get_mut(subscriber) {
            subs.remove(plugin);
            if subs.is_empty() {
                self.subscriptions.remove(subscriber);
            }
        }
    }

    /// Whether `subscriber` hears `plugin`'s changes.
    #[must_use]
    pub fn subscribes(&self, subscriber: &str, plugin: &str) -> bool {
        self.subscriptions
            .get(subscriber)
            .is_some_and(|s| s.contains(plugin))
    }

    /// `plugin` stopped: its values are withdrawn (its subscribers hear each go) and its
    /// subscriptions end.
    pub fn forget(&mut self, plugin: &str) {
        for (key, value) in self.values.remove(plugin).unwrap_or_default() {
            self.mark(plugin, &key, Some(value));
        }
        self.subscriptions.remove(plugin);
    }

    /// A frame begins: the changes of the frame before become due, each key once with its value
    /// now (none for a key changed back to what it was), and this frame's are gathered afresh.
    pub fn begin_frame(&mut self) {
        self.due = std::mem::take(&mut self.changing)
            .into_iter()
            .filter_map(|((plugin, key), before)| {
                let now = self.read(&plugin, &key).cloned();
                (now != before).then(|| (plugin, key, now.unwrap_or_default()))
            })
            .collect();
    }

    /// The changes due this frame, taken.
    pub fn take_due(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.due)
    }
}

#[cfg(test)]
mod tests {
    //! Behaviour: none (the board's bookkeeping as data; the testkit's status scenarios hold the
    //! behavior plugins see)

    use super::*;

    #[test]
    fn a_frames_changes_are_due_at_the_next_once_a_key_with_its_last_value() {
        let mut b = Board::default();
        b.publish("a", "state", Value::from("idle")).unwrap();
        b.publish("a", "state", Value::from("hunt")).unwrap();
        b.publish("a", "kills", Value::from(1)).unwrap();
        b.publish("a", "kills", Value::Nil).unwrap();
        assert!(
            b.take_due().is_empty(),
            "nothing is due in the frame it changed in"
        );
        b.begin_frame();
        assert_eq!(
            b.take_due(),
            [("a".to_owned(), "state".to_owned(), Value::from("hunt"))]
        );
        b.begin_frame();
        assert!(b.take_due().is_empty());
    }

    #[test]
    fn a_key_changed_back_within_a_frame_is_not_due() {
        let mut b = Board::default();
        b.publish("a", "state", Value::from("idle")).unwrap();
        b.begin_frame();
        b.take_due();
        b.publish("a", "state", Value::from("hunt")).unwrap();
        b.publish("a", "state", Value::from("idle")).unwrap();
        b.begin_frame();
        assert!(b.take_due().is_empty());
    }

    #[test]
    fn a_forgotten_plugins_values_are_due_withdrawn() {
        let mut b = Board::default();
        b.publish("a", "x", Value::from(1)).unwrap();
        b.publish("a", "y", Value::from(2)).unwrap();
        b.subscribe("a", "b").unwrap();
        b.begin_frame();
        b.take_due();
        b.forget("a");
        b.begin_frame();
        assert_eq!(
            b.take_due(),
            [
                ("a".to_owned(), "x".to_owned(), Value::Nil),
                ("a".to_owned(), "y".to_owned(), Value::Nil)
            ]
        );
        assert!(!b.subscribes("a", "b"));
        assert_eq!(b.read_all("a"), Value::Map(BTreeMap::new()));
    }
}
