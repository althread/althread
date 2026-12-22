use std::{collections::BTreeSet, fmt, hash::Hash, rc::Rc};

use crate::ast::token::literal::Literal;

use super::vec_map::VecMap;

/// A channel end: (process id, channel name). Names borrow from the compiled
/// project, so states never allocate them.
pub type ChannelKey<'a> = (usize, &'a str);

/// Key for a directed link that carries in-flight messages.
/// (from_pid, from_channel, to_pid, to_channel)
pub type ChannelLinkKey<'a> = (usize, &'a str, usize, &'a str);

pub type ChannelsState<'a> = VecMap<ChannelKey<'a>, Vec<Message>>;
pub type PendingDeliveriesState<'a> = VecMap<ChannelLinkKey<'a>, Vec<Message>>;
pub type ConnectionsState<'a> = VecMap<ChannelKey<'a>, ChannelKey<'a>>;

/// A message with the identity of the send that produced it.
///
/// Programs only see the payload. The sender and its clock identify one send in
/// an execution trace, and are ignored when the checker compares states.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Message {
    pub sender: usize,
    pub clock: usize,
    pub payload: Rc<Literal>,
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "(({}, {}), {})", self.sender, self.clock, self.payload)
    }
}

/// All the channels of a VM. Each map is copied only by the step that changes it.
#[derive(Debug, PartialEq, Eq, Hash, Clone, Default)]
pub struct Channels<'a> {
    /// The input buffer of each channel that a process can read from.
    states: Rc<ChannelsState<'a>>,
    connections: Rc<ConnectionsState<'a>>,
    /// Messages sent on a channel that is not connected yet.
    waiting_send: Rc<ChannelsState<'a>>,

    /// Messages that have been sent but not yet delivered to the receiver mailbox.
    /// Delivery preserves per-link FIFO. Empty queues are removed.
    pending_deliveries: Rc<PendingDeliveriesState<'a>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeliveryInfo<'a> {
    pub from_program_id: usize,
    pub to_program_id: usize,
    pub to_channel_name: &'a str,
    pub message: Message,
}

impl<'a> Channels<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Send a value to a channel. The message is kept aside until the channel is
    /// connected.
    pub fn send(&mut self, program_id: usize, channel_name: &'a str, value: Literal, clock: usize) {
        let message = Message {
            sender: program_id,
            clock,
            payload: Rc::new(value),
        };
        let queue = if let Some(&(to_pid, to_channel)) =
            self.connections.get(&(program_id, channel_name))
        {
            Rc::make_mut(&mut self.pending_deliveries).get_or_default((
                program_id,
                channel_name,
                to_pid,
                to_channel,
            ))
        } else {
            Rc::make_mut(&mut self.waiting_send).get_or_default((program_id, channel_name))
        };
        queue.reserve_exact(1);
        queue.push(message);
    }

    /// Connect a channel to the channel of another process. Messages that were
    /// waiting for the connection become deliverable.
    pub fn connect(
        &mut self,
        program_id: usize,
        channel_name: &'a str,
        to_program_id: usize,
        to_channel_name: &'a str,
    ) -> Result<(), String> {
        let from = (program_id, channel_name);
        if self.connections.contains_key(&from) {
            return Err("This channel name is already used as a source on this process".into());
        }
        Rc::make_mut(&mut self.connections).insert(from, (to_program_id, to_channel_name));

        if self.waiting_send.contains_key(&from) {
            let messages = Rc::make_mut(&mut self.waiting_send)
                .remove(&from)
                .unwrap_or_default();
            Rc::make_mut(&mut self.pending_deliveries)
                .get_or_default((program_id, channel_name, to_program_id, to_channel_name))
                .extend(messages);
        }
        Ok(())
    }

    /// Number of links that have at least one message to deliver.
    pub fn pending_link_count(&self) -> usize {
        self.pending_deliveries.len()
    }

    pub fn has_pending_deliveries(&self) -> bool {
        !self.pending_deliveries.is_empty()
    }

    pub fn has_buffered_message(&self, program_id: usize, channel_name: &str) -> bool {
        self.states
            .get(&(program_id, channel_name))
            .is_some_and(|queue| !queue.is_empty())
    }

    pub fn has_connection_from(&self, program_id: usize, channel_name: &str) -> bool {
        self.connections.contains_key(&(program_id, channel_name))
    }

    /// Deliver the oldest message of the link at `index` in the pending links.
    pub fn deliver(&mut self, index: usize) -> Option<DeliveryInfo<'a>> {
        let link = *self.pending_deliveries.get_index(index)?.0;
        let (from_program_id, _, to_program_id, to_channel_name) = link;

        let pending = Rc::make_mut(&mut self.pending_deliveries);
        let queue = pending.get_mut(&link)?;
        let message = queue.remove(0);
        if queue.is_empty() {
            pending.remove(&link);
        }

        let buffer =
            Rc::make_mut(&mut self.states).get_or_default((to_program_id, to_channel_name));
        buffer.reserve_exact(1);
        buffer.push(message.clone());

        Some(DeliveryInfo {
            from_program_id,
            to_program_id,
            to_channel_name,
            message,
        })
    }

    /// The oldest message of a channel, left in the channel.
    pub fn peek(&self, program_id: usize, channel_name: &'a str) -> Option<&Literal> {
        self.states
            .get(&(program_id, channel_name))?
            .first()
            .map(|message| message.payload.as_ref())
    }

    /// Remove the oldest message of a channel.
    pub fn pop(&mut self, program_id: usize, channel_name: &'a str) -> Option<Rc<Literal>> {
        let key = (program_id, channel_name);
        if self.states.get(&key)?.is_empty() {
            return None;
        }
        let queue = Rc::make_mut(&mut self.states).get_mut(&key)?;
        Some(queue.remove(0).payload)
    }

    /// The input buffer of each channel.
    pub fn state(&self) -> &ChannelsState<'a> {
        &self.states
    }

    pub fn pending_deliveries(&self) -> &PendingDeliveriesState<'a> {
        &self.pending_deliveries
    }

    pub fn connections(&self) -> &ConnectionsState<'a> {
        &self.connections
    }

    pub fn waiting_send(&self) -> &ChannelsState<'a> {
        &self.waiting_send
    }

    pub(super) fn same_execution_state(&self, other: &Self) -> bool {
        fn same_queues<K: Eq>(
            left: &Rc<VecMap<K, Vec<Message>>>,
            right: &Rc<VecMap<K, Vec<Message>>>,
        ) -> bool {
            Rc::ptr_eq(left, right)
                || (left.len() == right.len()
                    && left.iter().zip(right.iter()).all(
                        |((left_key, left), (right_key, right))| {
                            left_key == right_key
                                && left
                                    .iter()
                                    .map(|m| &m.payload)
                                    .eq(right.iter().map(|m| &m.payload))
                        },
                    ))
        }

        (Rc::ptr_eq(&self.connections, &other.connections) || self.connections == other.connections)
            && same_queues(&self.states, &other.states)
            && same_queues(&self.pending_deliveries, &other.pending_deliveries)
            && same_queues(&self.waiting_send, &other.waiting_send)
    }

    pub(super) fn hash_execution_state<H: std::hash::Hasher>(&self, state: &mut H) {
        fn hash_queues<K: Hash, H: std::hash::Hasher>(
            queues: &VecMap<K, Vec<Message>>,
            state: &mut H,
        ) {
            queues.len().hash(state);
            for (key, messages) in queues.iter() {
                key.hash(state);
                messages.len().hash(state);
                for message in messages {
                    message.payload.hash(state);
                }
            }
        }

        self.connections.hash(state);
        hash_queues(&self.states, state);
        hash_queues(&self.pending_deliveries, state);
        hash_queues(&self.waiting_send, state);
    }

    pub(super) fn broadcast_targets(&self, pid: usize, pattern: &str) -> Vec<&'a str> {
        self.connections
            .keys()
            .chain(self.waiting_send.keys())
            .filter(|(sender, name)| *sender == pid && name.starts_with(pattern))
            .map(|(_, name)| *name)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checker_channel_identity_ignores_trace_ids_but_keeps_fifo_payloads() {
        use std::{collections::hash_map::DefaultHasher, hash::Hasher};

        let mut left = Channels::new();
        let mut right = Channels::new();
        left.send(0, "out", Literal::Int(1), 1);
        left.send(0, "out", Literal::Int(2), 2);
        left.send(0, "other", Literal::Int(3), 3);

        right.send(0, "other", Literal::Int(3), 4);
        right.send(0, "out", Literal::Int(1), 5);
        right.send(0, "out", Literal::Int(2), 6);

        let hash = |channels: &Channels| {
            let mut state = DefaultHasher::new();
            channels.hash_execution_state(&mut state);
            state.finish()
        };
        assert_ne!(left, right);
        assert!(left.same_execution_state(&right));
        assert_eq!(hash(&left), hash(&right));

        Rc::make_mut(&mut right.waiting_send)
            .get_mut(&(0, "out"))
            .unwrap()
            .swap(0, 1);
        assert!(!left.same_execution_state(&right));
    }

    #[test]
    fn send_is_not_immediately_visible_until_delivery() {
        let mut channels = Channels::new();
        channels.connect(1, "out", 0, "in").unwrap();
        channels.send(1, "out", Literal::Int(42), 1);

        // Not delivered yet
        assert_eq!(channels.peek(0, "in"), None);
        assert!(channels.has_pending_deliveries());

        let delivery = channels.deliver(0).unwrap();
        assert_eq!(delivery.to_program_id, 0);
        assert_eq!(channels.peek(0, "in"), Some(&Literal::Int(42)));
        assert!(!channels.has_pending_deliveries());
    }

    #[test]
    fn messages_sent_before_the_connection_are_delivered_in_order() {
        let mut channels = Channels::new();
        channels.send(1, "out", Literal::Int(1), 1);
        channels.send(1, "out", Literal::Int(2), 2);
        assert!(!channels.has_pending_deliveries());

        channels.connect(1, "out", 0, "in").unwrap();
        assert!(channels.waiting_send().is_empty());
        channels.deliver(0).unwrap();
        channels.deliver(0).unwrap();
        assert_eq!(channels.pop(0, "in").as_deref(), Some(&Literal::Int(1)));
        assert_eq!(channels.pop(0, "in").as_deref(), Some(&Literal::Int(2)));
        assert_eq!(channels.pop(0, "in"), None);
    }

    #[test]
    fn delivery_can_interleave_between_senders() {
        let mut channels = Channels::new();
        channels.connect(1, "out", 0, "in").unwrap();
        channels.connect(2, "out", 0, "in").unwrap();
        channels.send(1, "out", Literal::Int(1), 1);
        channels.send(2, "out", Literal::Int(2), 1);
        assert_eq!(channels.pending_link_count(), 2);

        // Deliver the message of process 2 first, then the one of process 1.
        channels.deliver(1).unwrap();
        channels.deliver(0).unwrap();

        assert_eq!(channels.pop(0, "in").as_deref(), Some(&Literal::Int(2)));
        assert_eq!(channels.pop(0, "in").as_deref(), Some(&Literal::Int(1)));
    }
}
