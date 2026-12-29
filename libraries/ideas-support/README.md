# ideas-support

What other features hear of the ideas, in one shape.

Boards, the outline and scenes may link only ideas of their own project, and appearances shows an idea only in its own project. So each of them keeps which project an idea was captured in, from `idea.captured`. Boards, the outline and scenes keep it in [`belongings`](../belongings/README.md); appearances keeps it in its own catalog, beside the places it joins it with.

The listener is the same in all four. `projects_of_ideas_listener!(Listener, Core, "name")` lays it out in the feature's messaging crate, and the feature's core answers `HearsIdeaProjects::remember_idea_project`. Where the core keeps it is its own affair.

```rust
ideas_support::projects_of_ideas_listener!(
    RememberProjectsOfIdeasListener,
    BoardsCore,
    "boards-remember-projects-of-ideas"
);
```

The listener lives here rather than in `ideas-contract`, as every listener that keeps a copy of another feature's data lives beside that copy's support, not in the contract it hears.
