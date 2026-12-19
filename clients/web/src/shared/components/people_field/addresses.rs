use email::EmailAddress;

/// The addresses typed so far: those finished, each shown on its own,
/// and the one still being typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Addresses {
    pub(super) finished: Vec<String>,
    pub(super) typing: String,
}

impl Addresses {
    /// Takes in what the field holds now.
    /// Each address ended by a comma, a semicolon, a space or a new line is finished.
    /// What comes after the last of these is still being typed.
    pub(super) fn typed(&mut self, written: &str) {
        match written.rsplit_once(ends_an_address) {
            Some((done, rest)) => {
                for address in done.split(ends_an_address) {
                    self.add(address);
                }
                self.typing = rest.to_owned();
            }
            None => self.typing = written.to_owned(),
        }
    }

    /// Finishes the address being typed, as pressing Enter or sending does.
    pub(super) fn finish(&mut self) {
        let typing = std::mem::take(&mut self.typing);
        self.add(&typing);
    }

    pub(super) fn remove(&mut self, address: &str) {
        self.finished.retain(|held| held != address);
    }

    /// Removes the address finished last, as Backspace in an empty field does.
    pub(super) fn remove_last(&mut self) {
        self.finished.pop();
    }

    /// Every address to invite: those finished, and the one being typed.
    pub(super) fn all(&self) -> Vec<String> {
        let typing = self.typing.trim();
        let mut all = self.finished.clone();
        if !typing.is_empty() {
            all.push(typing.to_owned());
        }

        all
    }

    /// The first finished address that is not an email address, to be told.
    pub(super) fn first_broken(&self) -> Option<String> {
        self.finished
            .iter()
            .find(|address| !is_an_address(address))
            .cloned()
    }

    /// Whether these addresses and so many people picked beside them are more than the most invited at once.
    pub(super) fn too_many(&self, picked: usize, most: usize) -> bool {
        self.all().len() + picked > most
    }

    /// Whether these addresses may be invited with so many people picked beside them:
    /// someone at least, not more than the most invited at once, and each address an email address.
    pub(super) fn may_be_invited(&self, picked: usize, most: usize) -> bool {
        let all = self.all();

        all.len() + picked > 0
            && !self.too_many(picked, most)
            && all.iter().all(|address| is_an_address(address))
    }

    /// Adds an address unless it is blank or already there, in any case.
    pub(super) fn add(&mut self, address: &str) {
        let address = address.trim();
        let known = self
            .finished
            .iter()
            .any(|held| held.eq_ignore_ascii_case(address));
        if !address.is_empty() && !known {
            self.finished.push(address.to_owned());
        }
    }
}

fn ends_an_address(sign: char) -> bool {
    sign == ',' || sign == ';' || sign.is_whitespace()
}

pub(super) fn is_an_address(written: &str) -> bool {
    EmailAddress::new(written).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOST: usize = 20;

    fn typed(written: &str) -> Addresses {
        let mut addresses = Addresses::default();
        addresses.typed(written);

        addresses
    }

    #[test]
    fn an_address_is_finished_once_a_comma_semicolon_space_or_new_line_follows_it() {
        // given: three addresses, ended in each way, and one still being typed
        let addresses = typed("lena@example.org, tomas@example.net;priya@example.org\njonas@exa");

        // expect: the three are finished, the last is still typed
        assert_eq!(
            addresses.finished,
            ["lena@example.org", "tomas@example.net", "priya@example.org"]
        );
        assert_eq!(addresses.typing, "jonas@exa");
    }

    #[test]
    fn an_address_given_twice_is_kept_once_whatever_its_case() {
        // given: lena's address typed twice, once in capitals
        let mut addresses = typed("lena@example.org LENA@Example.org ");

        // when: it is typed a third time and finished
        addresses.typed("lena@example.org");
        addresses.finish();

        // then: it is kept once, and nothing is left being typed
        assert_eq!(addresses.finished, ["lena@example.org"]);
        assert_eq!(addresses.typing, "");
    }

    #[test]
    fn addresses_may_be_invited_only_while_each_is_one_and_there_are_not_too_many() {
        // given: nothing typed yet
        let mut addresses = Addresses::default();
        // expect: there is nobody to invite
        assert!(!addresses.may_be_invited(0, MOST));

        // when: an address is being typed
        addresses.typed("lena@example.org");
        // then: it may be invited before it is finished
        assert!(addresses.may_be_invited(0, MOST));

        // when: something that is no address is finished beside it
        addresses.typed("lena@example.org jonas@example ");
        // then: nothing may be invited, and the broken one is told
        assert!(!addresses.may_be_invited(0, MOST));
        assert_eq!(addresses.first_broken().as_deref(), Some("jonas@example"));

        // when: it is removed, and one address more than allowed is added
        addresses.remove("jonas@example");
        let more: Vec<_> = (0..MOST)
            .map(|n| format!("reader{n}@example.org"))
            .collect();
        addresses.typed(&format!("{} ", more.join(" ")));
        // then: they are too many
        assert!(addresses.too_many(0, MOST));
        assert!(!addresses.may_be_invited(0, MOST));

        // when: the last is removed again
        addresses.remove_last();
        // then: they may be invited
        assert_eq!(addresses.all().len(), MOST);
        assert!(addresses.may_be_invited(0, MOST));
    }

    #[test]
    fn people_picked_count_beside_the_addresses() {
        // given: nothing typed
        let mut addresses = Addresses::default();
        // expect: one person picked is someone to invite
        assert!(addresses.may_be_invited(1, MOST));

        // when: one address short of the most allowed is typed
        let typed: Vec<_> = (1..MOST)
            .map(|n| format!("reader{n}@example.org"))
            .collect();
        addresses.typed(&format!("{} ", typed.join(" ")));
        // then: one person more is still fine, and two are too many
        assert!(addresses.may_be_invited(1, MOST));
        assert!(addresses.too_many(2, MOST));
        assert!(!addresses.may_be_invited(2, MOST));
    }
}
