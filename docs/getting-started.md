# Getting started

This tutorial indexes a small sample repository and asks each question devscout answers. The
commands run in order, and each one shows the output that it prints. A test runs every `console`
block of this page against the sample. When an example goes stale, `cargo test` fails.

Contents: [1. Install devscout](#1-install-devscout) · [2. Copy the sample out of the checkout](#2-copy-the-sample-out-of-the-checkout) · [3. Index the sample](#3-index-the-sample) · [4. Find a definition](#4-find-a-definition) · [5. See who references it](#5-see-who-references-it) · [6. Read a declaration](#6-read-a-declaration) · [7. See what a change can break](#7-see-what-a-change-can-break) · [8. See which tests reach it](#8-see-which-tests-reach-it) · [9. Refresh the index](#9-refresh-the-index) · [10. Index your own repository](#10-index-your-own-repository) · [11. Where to go next](#11-where-to-go-next)

## 1. Install devscout

```sh
cargo install devscout-rs --locked
```

[Install](install.md) lists the release binaries and the build from source.

## 2. Copy the sample out of the checkout

`docs/sample/` holds eleven small files in C#, TypeScript and Rust. Copy the directory out of the
checkout and make it a Git repository. A copy is necessary. devscout takes the nearest `.git`
above its working directory as its root, so `init` inside the checkout indexes the whole
checkout.

```sh
git clone https://github.com/H3xas/devscout-rs
cp -R devscout-rs/docs/sample ~/scout-sample
cd ~/scout-sample
git init
git add .
git commit -m "sample"
```

## 3. Index the sample

`init` writes the index next to the repository and maps every source file in it.

```console
$ devscout init --no-hooks
devscout initialized at ...
languages: 6 .cs (Stable); 1 .rs, 3 .ts (Preview); 1 .md (present, not indexed)
hooks: skipped (--no-hooks)
map: mapped 11 files under . (preserved 0 agent purposes, downgraded 0 changed, 11 new, 0 removed, 9 ast signatures); graph rebuilt in ... (17 defs, 29 edges)
```

The `languages:` line names each suffix that the sample holds and the support level of its
language. `--no-hooks` skips the optional agent hooks. [Agent hooks](guides/agent-hooks.md)
describes what they add.

## 4. Find a definition

`find` answers a name search. It lists a definition at its source line, then the names in each
file that match.

```console
$ devscout find Order
src/IOrderRepository.cs:3  public interface IOrderRepository
src/Order.cs:3  public sealed class Order
src/OrderController.cs:5  public class OrderController
src/OrderRepository.cs:3  public class OrderRepository : IOrderRepository
src/OrderService.cs:3  public class OrderService
src/OrderServiceTests.cs:3  public class OrderServiceTests
src/OrderServiceTests.cs:6  public void PlaceSavesTheOrder()
src/order.ts:1  export interface Order {
src/order.ts:5  export function newOrder(id: string): Order {
src/lib.rs:26  fn adding_an_order_counts_it() {
src/Order.cs:3: class Order
src/OrderService.cs:3: class OrderService; Place
src/IOrderRepository.cs:3: interface IOrderRepository; Save
src/OrderRepository.cs:3: class OrderRepository : IOrderRepository; Save
src/order.ts:1: function newOrder | interface Order
src/OrderController.cs:5: class OrderController; Submit
src/OrderServiceTests.cs:3: class OrderServiceTests; PlaceSavesTheOrder
next: devscout read Shop.Data.IOrderRepository
```

## 5. See who references it

`refs` lists each inbound edge of a symbol. Every row names the source line and the rule that
produced the row. The header states the full count before any cap applies.

```console
$ devscout refs IOrderRepository
Shop.Data.IOrderRepository  (interface)  4 inbound (showing 4)
def: src/IOrderRepository.cs:3
inbound:
  inherits (1):
    src/OrderRepository.cs:3  inherits  public class OrderRepository : IOrderRepository
  uses-type (2):
    src/OrderService.cs:5  uses-type  private readonly IOrderRepository repository;
    src/OrderService.cs:7  uses-type  public OrderService(IOrderRepository repository)
  uses-member (1):
    src/OrderService.cs:14  uses-member  repository.Save(order);
next: devscout tests Shop.Data.IOrderRepository | devscout impact src/IOrderRepository.cs
```

## 6. Read a declaration

`read` shows the declaration and its inbound edges in one answer.

```console
$ devscout read OrderService.Place
Shop.Data.OrderService.Place  (member)  2 inbound (showing 2)
def: src/OrderService.cs:12
inbound:
  inherits (0):
  uses-type (0):
  uses-member (2):
    src/OrderController.cs:16  uses-member  service.Place(order);
    src/OrderServiceTests.cs:10  uses-member  service.Place(new Order { Id = "A-1" });
next: devscout tests Shop.Data.OrderService.Place | devscout impact src/OrderService.cs
```

An ambiguous name lists every candidate and exits with status 1. Add `--pick N` to answer the
nth candidate, or `--pick all` to answer each one in its own section.

## 7. See what a change can break

`impact` lists the files that reach a seed within a number of hops. The `via` column counts the
paths, and `top-symbols` names what carries the reach.

```console
$ devscout impact src/OrderRepository.cs --hops 2
impact: src/OrderRepository.cs  (file, seed files: src/OrderRepository.cs)  hops<=2  3 files (showing 3)
affected files: 3  shown: 3  dropped: 0 tests=1
file  hops  via  top-symbols
src/OrderService.cs  1  3  OrderRepository  via IOrderRepository (ctor-di), IOrderRepository
src/OrderServiceTests.cs  1  1  OrderRepository
src/OrderController.cs  2  3  OrderService
next: devscout refs Shop.Data.OrderRepository
```

## 8. See which tests reach it

`tests` lists the test files that reach a symbol, with the lines of each reference.

```console
$ devscout tests OrderService
tests for Shop.Data.OrderService  1 files (showing 1)
covered by 1 test file(s), 2 reference(s)

src/OrderServiceTests.cs
  Shop.Data.Tests.OrderServiceTests  lines: 9, 10
next: devscout impact src/OrderService.cs
```

## 9. Refresh the index

Run `map` after an edit. Only the changed files are parsed again.

```console
$ devscout map
mapped 11 files under . (preserved 0 agent purposes, downgraded 0 changed, 0 new, 0 removed, 9 ast signatures); graph unchanged
```

## 10. Index your own repository

Run `devscout init` at the root of a repository that holds C#, TypeScript or Rust. The index and
the graph live in `.scout/` under that root. [Storage](reference/storage.md) describes each
artifact, and [Environment variables](reference/environment.md) lists where the registry and the
content database go.

## 11. Where to go next

- [The agent guide](agent-guide.md) maps each common agent question to the command that answers it.
- [Concepts](concepts.md) explains the graph, the edge tiers and the seeds.
- [Troubleshooting](guides/troubleshooting.md) covers a stale, an empty or an ambiguous answer.
- [CLI reference](reference/cli.md) lists every command and flag.
