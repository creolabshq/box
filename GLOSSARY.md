# Box

Box is a personal dashboard that brings everyday time-saving tools together.

## Language

**Home**

The landing page of the dashboard.

**Tools**

The section of the navigation that lists each available **tool**.

**Tool**

A utility for a single task. Encoding and decoding Base64 strings are two operations of the same **tool**.

### Agent activity

**Main thread**

A conversation that represents one item of work, including the work of its **subagents**.

**Subagent**

An agent that another agent asks to handle part of the work in a **main thread**.

**Inactive main thread**

A **main thread** is inactive when it reports neither work in progress nor a pending request for user input.
It can be inactive while a **subagent** is still working.

**Machine**

A computer that runs T3 Code: this Mac, or one linked to it.
_Avoid_: environment, host

**Check**

One read of a **machine**’s projects and **main threads**.
_Avoid_: poll, sync

**Last known**

What Box shows for a **machine** whose latest complete **check** is no longer current: that check’s result, with its time.
_Avoid_: stale, saved, cached

### Distribution

**Release**

A published version of Box on GitHub Releases, from which people install Box or receive an **update**.
_Avoid_: build, drop

**Update**

The move of an installed Box to a newer **release** from inside Box.
_Avoid_: upgrade, patch

**Box Dev**

The edition of Box built from source for development and testing, which runs beside the installed Box under its own identity.
_Avoid_: debug build, beta
