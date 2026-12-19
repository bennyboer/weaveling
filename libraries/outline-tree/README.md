# outline-tree

The rules for the tree of an outline, written once for the server and the client.

**`Tree` holds the sections of a book as a tree.** Each section hangs at the top or under another, stands in an order among its siblings, has a title, and has scenes and ideas attached to it in the order they are read. The tree is generic over what names a section, what its title is and what can be attached, so the server keeps its own `SectionId` and `SectionTitle` and the browser its own.

**Every change is checked before it is made.** A section can be added, retitled, moved, promoted, demoted and removed, and something can be attached and detached. A change that does not fit returns why, as an `Unfit`, and leaves the tree as it was. The checks (`assert_addable`, `assert_movable`, `assert_attachable`, `assert_holds`) can also be asked alone, so the server decides on a command before it tells the change.

The server's outline decides and keeps its changes through the tree. The browser follows the changes told live through the same tree. So the outline an author sees never drifts from the outline the server keeps.

```rust
use outline_tree::{Tree, Unfit};

let mut book: Tree<&str, &str, &str> = Tree::new();
book.add("one", None, None, "Chapter 1").unwrap();
book.add("rain", Some("one"), None, "Rain").unwrap();
book.add("two", None, Some(&"one"), "Chapter 2").unwrap();

book.promote(&"rain").unwrap();
assert_eq!(book.top(), ["one", "rain", "two"]);

assert_eq!(book.move_to(&"one", Some("one"), None), Err(Unfit::WouldContainItself));
```
