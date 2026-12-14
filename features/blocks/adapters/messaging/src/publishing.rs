use blocks_core::BlockEvent;
use eventsourcing::Recorded;
use messaging::Message;

/// What a block's event is published as: nothing yet.
// TODO G13b5: block.added and block.lifted
pub fn message_for(_happened: &Recorded<BlockEvent>) -> Option<Message> {
    None
}
