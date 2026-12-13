use std::collections::BTreeSet;

use crate::error::GuestsError;
use crate::guest::Joining;
use crate::guests::GuestsCore;
use crate::id::{GuestId, KnownProjectGuestId};

impl GuestsCore {
    /// Forgets a guest as they asked, leaving the project as a guest.
    /// Every guest they joined its copies as is forgotten, with their sessions, names and addresses.
    /// Whom the project knows them as is forgotten too, consents included.
    /// A guest who left no address is known by nothing else, so they alone are forgotten.
    pub async fn forget_me(&self, guest: &GuestId, joined: &Joining) -> Result<(), GuestsError> {
        let known = crate::known_project_guests::known_as(&joined.who)
            .map(|who| KnownProjectGuestId::of(&joined.project, &who));
        let mut guests = BTreeSet::from([*guest]);
        if let Some(known) = &known
            && let Some(standing) = self.known_project_guest(known).await?
        {
            guests.extend(standing.guests().iter().copied());
        }

        for each in &guests {
            self.forget_guest(each).await?;
        }
        if let Some(known) = &known {
            self.known_forgotten(known, &guest.acting()).await?;
        }

        Ok(())
    }
}
