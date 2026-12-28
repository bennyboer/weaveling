use accounts_core::AccountTries;
use guests_core::GuestTries;
use limits::{RateLimit, TriesLimit};

/// The most a request to the API may carry, in bytes, unless the operator says otherwise.
/// A route that takes more, as an upload does, says so itself.
pub const LARGEST_REQUEST: usize = 1024 * 1024;

/// How often one IP address may ask for what anyone may ask without signing in, unless the
/// operator says otherwise: signing up, signing in, codes and guests' links.
/// Many people may share one IP address, so it is generous.
pub const EACH_IP_ADDRESS_ALLOWED: RateLimit = RateLimit::hourly(1000);

/// What the operator limits: how large a request may be, how much one account may hold,
/// how often it may do what fills the instance, and how many tries are free.
/// Past a rate limit, the account waits for its next stretch of time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstanceLimits {
    /// The most a request to the API may carry, in bytes.
    pub largest_request: usize,
    /// The projects one account may hold.
    pub projects_each_account: usize,
    /// The scenes one project may hold.
    pub scenes_each_project: usize,
    /// The reading copies one project may have.
    pub reading_copies_each_project: usize,
    pub starting_projects: RateLimit,
    pub making_reading_copies: RateLimit,
    /// Assets uploaded or copied.
    pub uploading: RateLimit,
    /// Drafts and replies begun, by an account or a guest alike.
    pub giving_feedback: RateLimit,
    /// People invited, into a project or as guests.
    pub inviting: RateLimit,
    /// What one IP address asks without signing in.
    pub each_ip_address: RateLimit,
    pub tries: InstanceTries,
}

/// How many tries each guard lets in free before each further one waits.
/// How long the waits grow stays each guard's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstanceTries {
    pub signing_in: TriesLimit,
    pub sending_codes: TriesLimit,
    pub checking_second_factor: TriesLimit,
    pub confirming_password: TriesLimit,
    pub guessing_codes: TriesLimit,
    pub asking_for_address_links: TriesLimit,
    /// One address invited, into a project or as a guest.
    pub inviting_an_address: TriesLimit,
    pub guest_passwords: TriesLimit,
    pub mailing_joined_links: TriesLimit,
    pub mailing_own_links_again: TriesLimit,
}

impl InstanceTries {
    pub fn of_accounts(&self) -> AccountTries {
        AccountTries {
            signing_in: self.signing_in,
            sending_codes: self.sending_codes,
            checking_second_factor: self.checking_second_factor,
            confirming_password: self.confirming_password,
            guessing_codes: self.guessing_codes,
        }
    }

    pub fn of_guests(&self) -> GuestTries {
        GuestTries {
            inviting_an_address: self.inviting_an_address,
            passwords: self.guest_passwords,
            mailing_joined_links: self.mailing_joined_links,
            mailing_own_links_again: self.mailing_own_links_again,
        }
    }
}

impl Default for InstanceTries {
    fn default() -> Self {
        let accounts = accounts_core::ACCOUNT_TRIES;
        let guests = guests_core::GUEST_TRIES;
        Self {
            signing_in: accounts.signing_in,
            sending_codes: accounts.sending_codes,
            checking_second_factor: accounts.checking_second_factor,
            confirming_password: accounts.confirming_password,
            guessing_codes: accounts.guessing_codes,
            asking_for_address_links: blocks_core::ADDRESS_LINKS_ASKED,
            inviting_an_address: invitations_core::INVITING_AN_ADDRESS,
            guest_passwords: guests.passwords,
            mailing_joined_links: guests.mailing_joined_links,
            mailing_own_links_again: guests.mailing_own_links_again,
        }
    }
}

impl Default for InstanceLimits {
    fn default() -> Self {
        Self {
            largest_request: LARGEST_REQUEST,
            projects_each_account: projects_core::PROJECTS_PER_ACCOUNT.most(),
            scenes_each_project: scenes_core::SCENES_PER_PROJECT.most(),
            reading_copies_each_project: readings_core::READING_COPIES_PER_PROJECT.most(),
            starting_projects: projects_core::STARTING_PROJECTS_ALLOWED,
            making_reading_copies: readings_core::MAKING_READING_COPIES_ALLOWED,
            uploading: assets_core::UPLOADING_ALLOWED,
            giving_feedback: feedback_core::GIVING_FEEDBACK_ALLOWED,
            inviting: invitations_core::INVITING_ALLOWED,
            each_ip_address: EACH_IP_ADDRESS_ALLOWED,
            tries: InstanceTries::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unless_told_a_request_carries_a_mebibyte_an_account_holds_two_hundred_projects_and_is_allowed_as_much_each_hour_as_the_features_say()
     {
        // expect: the limits unless told otherwise
        assert_eq!(
            InstanceLimits::default(),
            InstanceLimits {
                largest_request: 1024 * 1024,
                projects_each_account: 200,
                scenes_each_project: 10_000,
                reading_copies_each_project: 100,
                starting_projects: RateLimit::hourly(5),
                making_reading_copies: RateLimit::hourly(30),
                uploading: RateLimit::hourly(100),
                giving_feedback: RateLimit::hourly(300),
                inviting: RateLimit::hourly(20),
                each_ip_address: RateLimit::hourly(1000),
                tries: InstanceTries {
                    signing_in: TriesLimit::free(5),
                    sending_codes: TriesLimit::free(3),
                    checking_second_factor: TriesLimit::free(5),
                    confirming_password: TriesLimit::free(5),
                    guessing_codes: TriesLimit::free(10).waiting_at_most(time::Duration::days(1)),
                    asking_for_address_links: TriesLimit::free(3),
                    inviting_an_address: TriesLimit::free(3),
                    guest_passwords: TriesLimit::free(5),
                    mailing_joined_links: TriesLimit::free(3),
                    mailing_own_links_again: TriesLimit::free(3),
                },
            }
        );
    }

    #[test]
    fn unless_told_an_address_is_invited_as_often_into_a_project_as_as_a_guest() {
        // expect: the guests and the invitations let an address be invited as often free
        assert_eq!(
            guests_core::GUEST_TRIES.inviting_an_address,
            invitations_core::INVITING_AN_ADDRESS
        );
    }
}
