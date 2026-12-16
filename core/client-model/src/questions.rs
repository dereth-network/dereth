//! The game's Yes/No questions that follow a give or a use the interface for plugins sent: the
//! plugin's to answer, so the player is not asked. And the questions put to the character, which
//! the player is asked and a plugin may answer too.

use std::collections::VecDeque;

use dereth_primitives::ObjectId;

/// How long after the interface for plugins sent a give or a use a question may still follow it:
/// as long as a craft question may follow a plugin's combine.
pub const ACT_SECONDS: f64 = crate::crafting::USE_SECONDS;

/// What a plugin did that a question follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// It gave an item to someone.
    Give,
    /// It used an item, or used one on something.
    Use,
}

impl Act {
    /// The act's name as a plugin hears it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Give => "give",
            Self::Use => "use",
        }
    }
}

/// A question the server asked after a plugin's own give or use.
#[derive(Debug, Clone, PartialEq)]
pub struct ActQuestion {
    /// The server's context for the question, which the answer carries back.
    pub context: u32,
    /// The kind of question: 6, using an augmentation, or 7, a plain Yes/No.
    pub confirmation_type: i32,
    /// The question as the server put it.
    pub text: String,
    /// What the plugin did: a give or a use.
    pub after: Act,
    /// What it gave to, or what it used.
    pub object: ObjectId,
    /// When it was asked, by the client's clock.
    pub asked_at: f64,
}

/// The questions that follow a plugin's give or use, and what the client last gave or used.
#[derive(Debug, Clone, Default)]
pub struct PluginQuestions {
    /// The questions about a plugin's own give or use, unanswered, oldest first.
    pub questions: Vec<ActQuestion>,
    /// The last give or use the interface for plugins sent: what it was, what it went to, and
    /// when.
    pub plugin_act: Option<(Act, ObjectId, f64)>,
    /// The last give or use the client sent, whoever asked for it.
    pub last_act: Option<(Act, ObjectId)>,
}

impl PluginQuestions {
    /// The give or use a question asked `now` follows, when it is the one the interface for
    /// plugins sent last and the client has given or used nothing else since.
    #[must_use]
    pub fn plugins_act(&self, now: f64) -> Option<(Act, ObjectId)> {
        let (act, object, at) = self.plugin_act?;
        (now - at <= ACT_SECONDS && self.last_act == Some((act, object))).then_some((act, object))
    }

    /// Question `context`, taken off the list to be answered.
    pub fn take_question(&mut self, context: u32) -> Option<ActQuestion> {
        let i = self.questions.iter().position(|q| q.context == context)?;
        Some(self.questions.remove(i))
    }

    /// The server took back question `context` of `confirmation_type`: it is no one's to answer.
    pub fn withdrawn(&mut self, confirmation_type: i32, context: u32) {
        self.questions
            .retain(|q| !(q.confirmation_type == confirmation_type && q.context == context));
    }
}

/// The kinds of question put to the character that a plugin may answer as well as the player: an
/// allegiance sworn to the character (1), a fellowship invitation (4), and a plain Yes/No (7) that
/// no plugin's own give or use raised.
pub const PUT_TO_THE_CHARACTER: [i32; 3] = [1, 4, 7];

/// How many ended questions are remembered, for the plugins to hear of them.
const ENDED_KEPT: usize = 32;

/// A question put to the character, still open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PutQuestion {
    /// The server's context for it, which the answer carries back.
    pub context: u32,
    /// Its kind: 1, 4 or 7 ([`PUT_TO_THE_CHARACTER`]).
    pub confirmation_type: i32,
    /// The question as the server put it.
    pub text: String,
}

/// Who ended a question put to the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ender {
    /// The player, in the game's box.
    Player,
    /// A plugin's answer.
    Plugin,
    /// The server took it back unanswered.
    Server,
}

/// A question put to the character that has ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndedQuestion {
    pub context: u32,
    pub confirmation_type: i32,
    /// The question as the server put it.
    pub text: String,
    pub by: Ender,
    /// The answer; `None` when the server took it back.
    pub yes: Option<bool>,
    /// Its place among the endings, counted from 1.
    pub seq: u64,
}

/// The questions put to the character: those open, and the last few that ended.
#[derive(Debug, Clone, Default)]
pub struct CharacterQuestions {
    pub open: Vec<PutQuestion>,
    pub ended: VecDeque<EndedQuestion>,
    endings: u64,
}

impl CharacterQuestions {
    /// The server asks question `context` of `confirmation_type`; a kind no plugin may answer is
    /// not kept.
    pub fn ask(&mut self, confirmation_type: i32, context: u32, text: &str) {
        if !PUT_TO_THE_CHARACTER.contains(&confirmation_type) {
            return;
        }
        self.open
            .retain(|q| !(q.context == context && q.confirmation_type == confirmation_type));
        self.open.push(PutQuestion {
            context,
            confirmation_type,
            text: text.to_owned(),
        });
    }

    /// The open question `context`.
    #[must_use]
    pub fn get(&self, context: u32) -> Option<&PutQuestion> {
        self.open.iter().find(|q| q.context == context)
    }

    /// Question `context` ended, `by` whom and with what answer: it is taken off the open list and
    /// remembered as ended. `None` when it was not open.
    pub fn end(&mut self, context: u32, by: Ender, yes: Option<bool>) -> Option<PutQuestion> {
        let i = self.open.iter().position(|q| q.context == context)?;
        let q = self.open.remove(i);
        self.endings += 1;
        self.ended.push_back(EndedQuestion {
            context,
            confirmation_type: q.confirmation_type,
            text: q.text.clone(),
            by,
            yes,
            seq: self.endings,
        });
        while self.ended.len() > ENDED_KEPT {
            self.ended.pop_front();
        }
        Some(q)
    }

    /// The server took back question `context` of `confirmation_type`: that question alone ends,
    /// matched on its kind and number. A server also tells an inviter that their own fellowship
    /// invitation ended, under the invitee's number, which ends no question of the inviter's.
    pub fn withdrawn(&mut self, confirmation_type: i32, context: u32) {
        let gone = self
            .open
            .iter()
            .any(|q| q.confirmation_type == confirmation_type && q.context == context);
        if gone {
            self.end(context, Ender::Server, None);
        }
    }

    /// Whether question `context` of `confirmation_type` has ended, as far as is remembered.
    #[must_use]
    pub fn has_ended(&self, confirmation_type: i32, context: u32) -> bool {
        self.ended
            .iter()
            .any(|e| e.context == context && e.confirmation_type == confirmation_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_put_to_the_character_ends_once_and_is_remembered_by_who_ended_it() {
        let mut k = CharacterQuestions::default();
        k.ask(4, 0x95, "Join?");
        k.ask(1, 0x96, "Swear?");
        k.ask(5, 0x97, "Craft?");
        k.ask(6, 0x98, "Augment?");
        assert_eq!(
            k.open.iter().map(|q| q.context).collect::<Vec<_>>(),
            vec![0x95, 0x96],
            "only the kinds a plugin may answer"
        );
        assert_eq!(
            k.end(0x95, Ender::Plugin, Some(true))
                .map(|q| q.confirmation_type),
            Some(4)
        );
        assert_eq!(
            k.end(0x95, Ender::Player, Some(false)),
            None,
            "answered once"
        );
        assert!(k.has_ended(4, 0x95));
        k.withdrawn(1, 0x99);
        assert!(k.get(0x96).is_some(), "another question's withdrawal");
        k.withdrawn(1, 0x96);
        assert!(k.open.is_empty());
        let ended: Vec<_> = k
            .ended
            .iter()
            .map(|e| (e.context, e.by, e.yes, e.seq))
            .collect();
        assert_eq!(
            ended,
            vec![
                (0x95, Ender::Plugin, Some(true), 1),
                (0x96, Ender::Server, None, 2)
            ]
        );
    }

    #[test]
    fn a_fellowship_invitation_is_taken_back_by_its_own_number_alone() {
        let mut k = CharacterQuestions::default();
        k.ask(4, 0x95, "Join?");
        k.ask(7, 0x97, "Accept?");
        k.withdrawn(4, 0x1234);
        assert_eq!(
            k.open.iter().map(|q| q.context).collect::<Vec<_>>(),
            vec![0x95, 0x97],
            "another invitation's"
        );
        k.withdrawn(7, 0x95);
        assert!(k.get(0x95).is_some(), "another kind's");
        k.withdrawn(4, 0x95);
        assert_eq!(
            k.open.iter().map(|q| q.context).collect::<Vec<_>>(),
            vec![0x97]
        );
        assert_eq!(
            k.ended.back().map(|e| (e.context, e.by, e.yes)),
            Some((0x95, Ender::Server, None))
        );
    }

    #[test]
    fn a_question_is_the_plugins_only_while_its_give_or_use_was_the_last_sent() {
        let (npc, gem) = (ObjectId(1), ObjectId(2));
        let mut k = PluginQuestions {
            plugin_act: Some((Act::Give, npc, 10.0)),
            last_act: Some((Act::Give, npc)),
            ..PluginQuestions::default()
        };
        assert_eq!(k.plugins_act(12.0), Some((Act::Give, npc)));
        assert_eq!(
            k.plugins_act(10.0 + ACT_SECONDS + 1.0),
            None,
            "too long after"
        );
        // The player used something since.
        k.last_act = Some((Act::Use, gem));
        assert_eq!(k.plugins_act(12.0), None);
        // The plugin's own use, the last the client sent: the plugin's.
        k.plugin_act = Some((Act::Use, gem, 10.0));
        assert_eq!(k.plugins_act(12.0), Some((Act::Use, gem)));
    }

    #[test]
    fn a_question_taken_back_by_the_server_is_no_ones() {
        let q = |context, confirmation_type| ActQuestion {
            context,
            confirmation_type,
            text: String::new(),
            after: Act::Give,
            object: ObjectId(1),
            asked_at: 0.0,
        };
        let mut k = PluginQuestions {
            questions: vec![q(1, 7), q(2, 6)],
            ..PluginQuestions::default()
        };
        k.withdrawn(6, 1);
        assert_eq!(k.questions.len(), 2, "another kind's withdrawal");
        k.withdrawn(7, 1);
        assert_eq!(k.questions, vec![q(2, 6)]);
        assert_eq!(k.take_question(2), Some(q(2, 6)));
        assert!(k.questions.is_empty());
    }
}
