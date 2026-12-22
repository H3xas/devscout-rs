#!/usr/bin/env python3
"""Resolve CI event comparisons before invoking the policy inventory."""

import os
import re
import subprocess
import sys


ZERO_SHA = "0" * 40
REVIEWED_0110 = "111f452ed5a5aedb42035ffc76b17d041fd63934"
RELEASE_REF = re.compile(r"release/[0-9]+\.[0-9]+\.[0-9]+\Z")
OID = re.compile(r"[0-9a-f]{40}\Z")
REMOTE = "refs/remotes/origin/"


class Unreadable(ValueError):
    pass


def git(*args):
    result = subprocess.run(["git", *args], capture_output=True, text=True)
    if result.returncode:
        raise Unreadable("cannot verify Git history or refs")
    return result.stdout.strip()


def require(condition, message):
    if not condition:
        raise Unreadable(message)


def commit(oid):
    require(OID.fullmatch(oid) and oid != ZERO_SHA, "expected a full commit SHA")
    require(git("rev-parse", "--verify", "--end-of-options", oid + "^{commit}") == oid,
            "expected a commit object")
    return oid


def ref_commit(ref):
    git("check-ref-format", ref)
    oid = git("show-ref", "--hash", "--verify", ref)
    return git("rev-parse", "--verify", "--end-of-options", oid + "^{commit}")


def parents(oid):
    return git("show", "-s", "--format=%P", oid).split()


def ancestor(older, newer):
    git("merge-base", "--is-ancestor", older, newer)


def default_tip(default):
    require(default not in ("", "HEAD"), "missing or unusable default branch")
    return ref_commit(REMOTE + default)


def release_policy(branch, source, checkout, target):
    if branch == "release/0.11.0":
        base = commit(REVIEWED_0110)
    elif branch == "release/0.11.1":
        previous_merge = ref_commit("refs/tags/v0.11.0")
        previous_parents = parents(previous_merge)
        require(len(previous_parents) == 2, "previous release tag does not name a two-parent merge")
        ancestor(previous_merge, target)
        base = previous_parents[1]
        ancestor(commit(REVIEWED_0110), base)
    else:
        raise Unreadable("release branch has no reviewed policy base")
    require(base != source, "reviewed policy base must precede the release source")
    ancestor(base, source)
    ancestor(source, checkout)
    return base


def pull_request(env, default):
    base = env.get("BASE", "")
    submitted = env.get("SUBMITTED_HEAD", "")
    require(base and submitted, "the pull request needs its target ref and submitted head")
    branch = env.get("PR_SOURCE", "")
    if (default and env.get("PR_TARGET") == default and env.get("PR_SAME_REPOSITORY") == "true"
            and RELEASE_REF.fullmatch(branch)):
        target = commit(env.get("PR_TARGET_SHA", ""))
        source = commit(submitted)
        checkout = git("rev-parse", "HEAD")
        require(base == "origin/" + default and parents(checkout) == [target, source],
                "release PR checkout does not match the event target and submitted head")
        policy = release_policy(branch, source, checkout, target)
        return ["--base", policy, "--submitted-head", source, "--submitted-base", target]
    return ["--base", base, "--submitted-head", submitted]


def push(env, default):
    base = env.get("BASE", "")
    current_ref = env.get("GITHUB_REF", "")
    created = env.get("CREATED") == "true"
    if base == ZERO_SHA or created:
        require(base == ZERO_SHA and created and current_ref.startswith("refs/heads/")
                and current_ref != "refs/heads/" + default,
                "branch creation needs a zero before SHA and a different default branch")
        git("check-ref-format", current_ref)
        target = default_tip(default)
        branch = current_ref.removeprefix("refs/heads/")
        if RELEASE_REF.fullmatch(branch):
            checkout = git("rev-parse", "HEAD")
            return ["--base", release_policy(branch, checkout, checkout, target)]
        return ["--base", target]
    if default and current_ref == "refs/heads/" + default:
        checkout = git("rev-parse", "HEAD")
        merge = parents(checkout)
        if len(merge) == 2 and merge[0] == base:
            branches = git("for-each-ref", "--format=%(refname:lstrip=3)", "--points-at=" + merge[1],
                           REMOTE + "release/").splitlines()
            releases = [branch for branch in branches if RELEASE_REF.fullmatch(branch)]
            if releases:
                require(len(releases) == 1, "merge source matches multiple release branches")
                return ["--base", release_policy(releases[0], merge[1], checkout, commit(base))]
    return ["--base", base]


def main():
    event = os.environ.get("GITHUB_EVENT_NAME")
    default = os.environ.get("DEFAULT_BRANCH", "")
    try:
        if event == "pull_request":
            args = pull_request(os.environ, default)
        elif event == "push":
            args = push(os.environ, default)
        else:
            raise Unreadable("expected a push or pull request event")
    except (Unreadable, OSError, UnicodeError) as error:
        print(f"preflight: unreadable-input: CI policy comparison: {error}", file=sys.stderr)
        return 2
    os.execv(sys.executable, [sys.executable, "tools/check-test-temp-cleanup.py", "--",
                              "sh", "tools/preflight.sh", *args])


if __name__ == "__main__":
    sys.exit(main())
