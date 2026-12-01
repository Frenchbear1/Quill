<script lang="ts">
  import {
    Play, Square, ChevronDown, RefreshCw, LoaderCircle, GitBranch, Globe, FolderGit2, FolderOpen, SquareTerminal, Code,
    Package, Check, X, CircleAlert, CircleCheck, ArrowDownToLine, Search, UserRound, LogOut, UserPlus, Files, Download,
    TriangleAlert, Trash2, Undo2, FolderInput, Plus, Ellipsis, Upload, Share2, Sparkles, RotateCcw, CloudDownload,
    Stethoscope, EyeOff, Eye,
  } from "@lucide/svelte";
  import { onMount } from "svelte";
  import { ago } from "../fmt";
  import { showMenu } from "../actions";
  import { api } from "../api";
  import { openTab, toast, type MenuItem, type Tab } from "../store.svelte";
  import { newTerminal } from "../term/terms.svelte";
  import {
    cancelCheck, cancelSync, checkAll, checkOne, failing, fixFile, getFile, healthOf, ignoreFailure, isRunning, loadEditors,
    loadHealth, play, proj, pullOne, refresh, refreshAuth, resetPlay, retry, setSort, setTarget, signIn, signOut, sorted,
    startSync, stop, switchAccount, targetOf, type Target,
  } from "../projects/store.svelte";
  import { papi, type Outcome, type Project } from "../projects/api";

  let { tab }: { tab: Tab } = $props();

  onMount(() => {
    refresh(true);
    refreshAuth();
    loadEditors();
    loadHealth();
    // Status can change outside Quill (commits in an editor), so refresh when you come back.
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  });

  const list = $derived(sorted());
  const links = (p: Project) => (p.slug ? proj.links[p.slug] : undefined);

  function status(p: Project): { text: string; tone: "ok" | "warn" | "info" | "muted" } {
    if (!p.url) return { text: "Not on GitHub", tone: "muted" };
    if (p.changed) return { text: `${p.changed} ${p.changed === 1 ? "change" : "changes"} here`, tone: "warn" };
    if (p.ahead) return { text: `${p.ahead} to push`, tone: "info" };
    if (p.behind) return { text: `${p.behind} behind GitHub`, tone: "info" };
    return { text: "Up to date", tone: "ok" };
  }

  const targetLabel: Record<Target, string> = { local: "Run on this PC", homepage: "Open the website", pages: "Open GitHub Pages", release: "Open the latest release" };

  function playMenu(e: MouseEvent, p: Project) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const l = links(p);
    const t = targetOf(p);
    const items: MenuItem[] = [
      { label: p.play.canPlay && p.play.action !== "none" ? `Run on this PC · ${p.play.label}` : "Run on this PC (no run step found)", icon: Play, disabled: p.play.action === "none", run: () => play(p, "local") },
    ];
    if (l?.homepage) items.push({ label: "Open the website", icon: Globe, run: () => play(p, "homepage") });
    if (l?.pages && l.pages !== l.homepage) items.push({ label: "Open GitHub Pages", icon: Globe, run: () => play(p, "pages") });
    if (l?.release) items.push({ label: "Open the latest release", icon: Package, run: () => play(p, "release") });
    const choices: Target[] = (["local", "homepage", "pages", "release"] as Target[]).filter(
      (x) => x === "local" || (x === "homepage" && l?.homepage) || (x === "pages" && l?.pages) || (x === "release" && l?.release),
    );
    if (choices.length > 1) {
      items.push("-", {
        label: "Play button does",
        submenu: choices.map((c) => ({ label: targetLabel[c], checked: t === c, run: () => setTarget(p, c) })),
      });
    }
    items.push("-", { label: "Open folder", icon: FolderOpen, run: () => tab.navigate(p.path) });
    items.push({ label: "Open in a new tab", icon: Files, run: () => openTab(p.path) });
    items.push({ label: "Open terminal here", icon: SquareTerminal, run: () => newTerminal({ cwd: p.path, title: p.name }) });
    for (const ed of proj.editors) items.push({ label: `Open in ${ed.label}`, icon: Code, run: () => papi.openIn(ed.id, p.path).catch((x) => toast(String(x), "error")) });
    if (l?.repo || p.slug) items.push({ label: "Open on GitHub", icon: FolderGit2, run: () => api.open(l?.repo || `https://github.com/${p.slug}`) });
    items.push("-");
    items.push({ label: "Check GitHub for changes", icon: CloudDownload, run: () => checkOne(p) });
    if (p.url) items.push({ label: p.changed ? `Upload ${p.changed} ${p.changed === 1 ? "change" : "changes"}…` : "Upload to GitHub…", icon: Upload, run: () => (proj.dialog = { kind: "upload", path: p.path, items: [] }) });
    items.push({ label: "Share…", icon: Share2, run: () => (proj.dialog = { kind: "share", path: p.path }) });
    items.push("-");
    const h = healthOf(p);
    items.push({ label: "Check that Play works", icon: Stethoscope, run: () => checkAll([p]) });
    items.push({ label: "Fix Play with ChatGPT…", icon: Sparkles, run: () => (proj.dialog = { kind: "fix", path: p.path }) });
    if (h && (h.status === "fail" || h.status === "warn")) {
      items.push(h.ignored
        ? { label: "Stop ignoring the failed check", icon: Eye, run: () => ignoreFailure(p, false) }
        : { label: "Ignore the failed check", icon: EyeOff, run: () => ignoreFailure(p, true) });
    }
    if (p.play.kind === "custom") items.push({ label: "Reset Play to automatic", icon: RotateCcw, run: () => resetPlay(p) });
    showMenu(r.left, r.bottom + 4, items);
  }

  function moreMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const f = failing().length;
    showMenu(r.right - 260, r.bottom + 4, [
      { label: "Check that every project's Play works", icon: Stethoscope, disabled: !!proj.check?.running, run: () => checkAll() },
      { label: f ? `Fix ${f} failing with ChatGPT…` : "Fix failing projects with ChatGPT…", icon: Sparkles, disabled: !f, run: () => (proj.dialog = { kind: "fix", path: null }) },
      "-",
      { label: "Show plain files instead", icon: Files, run: () => (proj.filesFor = new Set([...proj.filesFor, tab.id])) },
    ]);
  }

  function rowMenu(e: MouseEvent, p: Project) {
    e.preventDefault();
    playMenu(e, p);
  }

  function accountMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const a = proj.auth;
    const items: MenuItem[] = [];
    if (!a?.ghFound) {
      items.push({ label: "Install the GitHub CLI…", icon: Download, run: () => api.open("https://cli.github.com") });
    } else {
      for (const acc of a.accounts) items.push({ label: acc.user, icon: UserRound, checked: acc.active, run: () => !acc.active && switchAccount(acc.user) });
      if (a.accounts.length) items.push("-");
      items.push({ label: a.accounts.length ? "Sign in with another account…" : "Sign in to GitHub…", icon: UserPlus, run: signIn });
      if (a.user) items.push({ label: `Sign out of ${a.user}`, icon: LogOut, run: () => signOut(a.user!) });
    }
    items.push("-", { label: "Show plain files instead", icon: Files, run: () => (proj.filesFor = new Set([...proj.filesFor, tab.id])) });
    showMenu(r.right - 240, r.bottom + 4, items);
  }

  function sortMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    showMenu(r.left, r.bottom + 4, [
      { label: "Recently changed", checked: proj.sort === "edited", run: () => setSort("edited") },
      { label: "Needs attention first", checked: proj.sort === "status", run: () => setSort("status") },
      { label: "Name", checked: proj.sort === "name", run: () => setSort("name") },
    ]);
  }

  const resultsShown = $derived(
    proj.sync ? proj.sync.results.filter((r) => r.state !== "Current" && r.state !== "Skipped") : [],
  );
  const counts = $derived.by(() => {
    const c = { Updated: 0, Cloned: 0, Current: 0, Paused: 0, Error: 0 };
    for (const r of proj.sync?.results ?? []) c[r.state === "Skipped" ? "Current" : r.state]++;
    return c;
  });
  const stateIcon = (r: Outcome) => (r.state === "Paused" ? TriangleAlert : r.state === "Error" ? CircleAlert : CircleCheck);
  const kindLabel: Record<string, string> = { new: "new file", edited: "edited", deleted: "deleted", added: "new (staged)", renamed: "renamed", conflict: "conflict", blocking: "in the way" };
</script>

<div class="projects">
  <div class="bar">
    <div class="title">
      <h2>Projects</h2>
      <span class="count">{proj.list.length}</span>
    </div>
    <label class="find">
      <Search size={14} />
      <input placeholder="Find a project" bind:value={proj.filter} aria-label="Find a project" />
    </label>
    <button class="btn ghost" onclick={sortMenu}>
      {proj.sort === "edited" ? "Recently changed" : proj.sort === "status" ? "Needs attention" : "Name"}
      <ChevronDown size={13} />
    </button>
    <button class="icon-btn" title="Refresh" aria-label="Refresh" onclick={() => refresh(true)}>
      {#if proj.loading}<span class="spin"><LoaderCircle size={15} /></span>{:else}<RefreshCw size={15} />{/if}
    </button>
    <span class="grow"></span>
    <button class="account" onclick={accountMenu} aria-label="GitHub account">
      {#if proj.auth?.user}
        <span class="avatar">{proj.auth.user[0].toUpperCase()}</span>
        <span class="who">{proj.auth.user}</span>
      {:else if proj.auth && !proj.auth.ghFound}
        <CircleAlert size={14} /> <span class="who">GitHub CLI needed</span>
      {:else}
        <UserRound size={14} /> <span class="who">Sign in</span>
      {/if}
      <ChevronDown size={13} />
    </button>
    <button class="btn" onclick={() => (proj.dialog = { kind: "add" })}><Plus size={15} /> Add</button>
    <button class="btn primary" disabled={!!proj.sync?.running || !proj.auth?.signedIn} onclick={startSync}>
      <ArrowDownToLine size={15} /> Update Local GitHub
    </button>
    <button class="icon-btn" aria-label="More" onclick={moreMenu}><Ellipsis size={16} /></button>
  </div>

  {#if proj.check}
    {@const c = proj.check}
    {@const f = failing().length}
    <div class="sync">
      <div class="sync-line">
        {#if c.running}<span class="spin"><LoaderCircle size={15} /></span>{:else if f}<TriangleAlert size={16} />{:else}<CircleCheck size={16} />{/if}
        <span class="phase">
          {#if c.running}Checking Play · {c.done} of {c.total}{c.name ? ` · ${c.name}` : ""}{:else}Play check: {c.summary}{/if}
        </span>
        <span class="grow"></span>
        {#if c.running}
          <button class="btn" onclick={cancelCheck}>Stop</button>
        {:else}
          {#if f}<button class="btn small primary" onclick={() => (proj.dialog = { kind: "fix", path: null })}><Sparkles size={13} /> Fix {f} with ChatGPT</button>{/if}
          <button class="icon-btn" aria-label="Dismiss" onclick={() => (proj.check = null)}><X size={15} /></button>
        {/if}
      </div>
      {#if c.running}<div class="meter"><span style:width="{c.total ? (c.done / c.total) * 100 : 4}%"></span></div>{/if}
    </div>
  {/if}

  {#if proj.sync}
    {@const s = proj.sync}
    <div class="sync" class:bad={!!s.error}>
      {#if s.running}
        <div class="sync-line">
          <span class="spin"><LoaderCircle size={15} /></span>
          <span class="phase">{s.phase}{s.total ? ` · ${s.done} of ${s.total}` : "…"}</span>
          <span class="grow"></span>
          <button class="btn" onclick={cancelSync}>Cancel</button>
        </div>
        <div class="meter"><span style:width="{s.total ? (s.done / s.total) * 100 : 4}%"></span></div>
      {:else}
        <div class="sync-line">
          {#if s.error}<CircleAlert size={16} />{:else}<CircleCheck size={16} />{/if}
          <span class="phase">{s.error ?? (s.results.length ? `Checked ${s.results.length} ${s.results.length === 1 ? "project" : "projects"}` : s.summary)}</span>
          <span class="grow"></span>
          <button class="icon-btn" aria-label="Dismiss" onclick={() => (proj.sync = null)}><X size={15} /></button>
        </div>
        {#if s.warning}<p class="warn">{s.warning}</p>{/if}
      {/if}
      {#if s.results.length}
        <div class="chips">
          {#if counts.Updated}<span class="chip ok">{counts.Updated} updated</span>{/if}
          {#if counts.Cloned}<span class="chip ok">{counts.Cloned} downloaded</span>{/if}
          <span class="chip">{counts.Current} up to date</span>
          {#if counts.Paused}<span class="chip warn">{counts.Paused} paused</span>{/if}
          {#if counts.Error}<span class="chip bad">{counts.Error} {counts.Error === 1 ? "error" : "errors"}</span>{/if}
        </div>
      {/if}
      {#if resultsShown.length}
        <ul class="results">
          {#each resultsShown as r (r.name)}
            {@const I = stateIcon(r)}
            <li class="res {r.state.toLowerCase()}">
              <div class="res-head">
                <I size={14} />
                <b>{r.name}</b>
                <span class="muted">{r.detail}</span>
                <span class="grow"></span>
                {#if r.state === "Paused" || r.state === "Error"}
                  <button class="btn small" onclick={() => retry(r.name)}>Check again</button>
                {/if}
              </div>
              {#if r.info?.files?.length}
                <ul class="files">
                  {#each r.info.files.slice(0, 40) as f (f.path)}
                    <li>
                      <span class="fk">{kindLabel[f.kind] ?? f.kind}</span>
                      <span class="fp" title={f.path}>{f.path}</span>
                      <span class="grow"></span>
                      <button class="mini" title="Move it to _Set aside in your projects folder" onclick={() => fixFile(r.name, f.path, "move")}><FolderInput size={12} /> Move out</button>
                      {#if f.kind === "edited" || f.kind === "deleted"}
                        <button class="mini" title="Go back to the GitHub version (your edit is lost)" onclick={() => fixFile(r.name, f.path, "restore")}><Undo2 size={12} /> Undo edit</button>
                      {:else}
                        <button class="mini" title="Send it to the Recycle Bin" onclick={() => fixFile(r.name, f.path, "delete")}><Trash2 size={12} /> Delete</button>
                      {/if}
                    </li>
                  {/each}
                  {#if r.info.files.length > 40 || r.info.moreFiles}
                    <li class="muted">…and {r.info.files.length - 40 + r.info.moreFiles > 0 ? r.info.files.length - Math.min(40, r.info.files.length) + r.info.moreFiles : 0} more</li>
                  {/if}
                </ul>
              {/if}
              {#if r.info?.commits?.length}
                <ul class="files">
                  {#each r.info.commits.slice(0, 5) as c}<li><span class="fk">local commit</span><span class="fp">{c}</span></li>{/each}
                </ul>
              {/if}
              {#if r.info?.onBranch}
                <p class="muted note">On branch {r.info.onBranch}. Switch back to {r.branch} to update it.</p>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}

  {#if proj.auth && !proj.auth.ghFound}
    <div class="notice">
      <CircleAlert size={16} />
      <span>Update Local GitHub and the online links need the GitHub CLI and Git. Play works without them.</span>
      <button class="btn small" onclick={() => api.open("https://cli.github.com")}>Get the GitHub CLI</button>
    </div>
  {:else if proj.auth && !proj.auth.signedIn}
    <div class="notice">
      <UserRound size={16} />
      <span>Sign in to GitHub to update your projects and see their websites and releases.</span>
      <button class="btn small primary" onclick={signIn}>Sign in</button>
    </div>
  {/if}

  <div class="list">
    {#each list as p (p.path)}
      {@const st = status(p)}
      {@const l = links(p)}
      {@const running = isRunning(p)}
      {@const hp = healthOf(p)}
      <div
        class="row"
        role="listitem"
        ondblclick={() => tab.navigate(p.path)}
        oncontextmenu={(e) => rowMenu(e, p)}
      >
        <div class="main">
          <div class="name">
            <span class="n">{p.name}</span>
            {#if l?.private}<span class="tag">private</span>{/if}
            {#if p.branch && !["main", "master"].includes(p.branch)}<span class="tag"><GitBranch size={11} />{p.branch}</span>{/if}
          </div>
          <div class="sub">
            <span class="dot {st.tone}"></span>
            <span>{st.text}</span>
            <span class="sep"></span>
            <span title="Newest edit">{p.edited ? ago(p.edited) : ""}</span>
            {#if p.play.action !== "none"}
              <span class="sep"></span>
              <span class="kind" title={p.play.detail}>{p.play.label}</span>
            {/if}
            {#if hp && (hp.status === "fail" || hp.status === "warn") && !hp.ignored}
              <span class="sep"></span>
              <span class="badbadge" title={hp.problem}><TriangleAlert size={11} /> Play {hp.status === "fail" ? "failed" : "unsure"}</span>
            {/if}
          </div>
          {#if l?.description}<div class="desc">{l.description}</div>{/if}
        </div>
        <div class="actions">
          {#if p.url}
            <button class="icon-btn" class:on={proj.open?.path === p.path} title="Check GitHub for changes to this project" aria-label="Check GitHub for changes" onclick={() => checkOne(p)}>
              {#if proj.open?.path === p.path && proj.open.loading}<span class="spin"><LoaderCircle size={15} /></span>{:else}<CloudDownload size={15} />{/if}
            </button>
          {/if}
          {#if p.behind && !p.changed}
            <button class="btn small" title="Bring in what's new from GitHub (never overwrites your work)" onclick={() => pullOne(p)}>Pull</button>
          {/if}
          {#if running}
            <button class="btn small stop" onclick={() => stop(p)}><Square size={12} /> Stop</button>
          {/if}
          <div class="split">
            <button
              class="btn small primary"
              disabled={targetOf(p) === "local" && p.play.action === "none"}
              title={targetOf(p) === "local" ? `${p.play.label}: ${p.play.detail}` : targetLabel[targetOf(p)]}
              onclick={() => play(p)}
            >
              {#if targetOf(p) === "local"}<Play size={12} />{:else}<Globe size={12} />{/if}
              Play
            </button>
            <button class="btn small primary caret" aria-label="More ways to open {p.name}" onclick={(e) => playMenu(e, p)}><ChevronDown size={12} /></button>
          </div>
        </div>
      </div>
      {#if proj.open?.path === p.path && !proj.open.loading}
        {@const o = proj.open}
        <div class="incoming">
          {#if o.error}
            <p class="err"><CircleAlert size={14} /> {o.error}</p>
          {:else if o.data}
            {@const inc = o.data}
            {#if !inc.behind}
              <p class="muted"><CircleCheck size={14} /> GitHub has nothing new for {p.name}{inc.ahead ? `, and you have ${inc.ahead} commit${inc.ahead === 1 ? "" : "s"} to push` : ""}.</p>
            {:else}
              <div class="inc-head">
                <b>GitHub has {inc.behind} new commit{inc.behind === 1 ? "" : "s"} · {inc.files.length} file{inc.files.length === 1 ? "" : "s"} changed</b>
                <span class="grow"></span>
                <button class="btn small primary" disabled={inc.local.length > 0 && inc.files.some((f) => inc.local.includes(f[0]))} title="Bring everything in (stops if it would touch your edits)" onclick={() => pullOne(p)}>Pull all</button>
              </div>
              {#if inc.commits.length}
                <ul class="commits">{#each inc.commits.slice(0, 6) as c}<li>{c}</li>{/each}</ul>
              {/if}
              <ul class="files">
                {#each inc.files as [f, st] (f)}
                  {@const mine = inc.local.includes(f)}
                  <li>
                    <span class="fk">{st === "A" ? "new" : st === "D" ? "deleted" : "changed"}</span>
                    <span class="fp" title={f}>{f}</span>
                    <span class="grow"></span>
                    {#if mine}
                      <span class="muted small">you changed it here</span>
                    {:else}
                      <button class="mini" title="Bring just this file over from GitHub" onclick={() => getFile(p, f)}><ArrowDownToLine size={12} /> Get</button>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          {/if}
        </div>
      {/if}
    {:else}
      {#if proj.loaded}
        <div class="empty">
          <p class="big">No Git projects in this folder yet</p>
          <p class="muted">Sign in and press Update Local GitHub to download your repositories here.</p>
        </div>
      {:else}
        <div class="empty"><span class="spin"><LoaderCircle size={20} /></span></div>
      {/if}
    {/each}
  </div>
</div>

<style>
  .projects {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    overflow: hidden;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 16px 10px;
    border-bottom: 1px solid var(--line);
    min-width: 0;
  }
  .bar > * {
    flex-shrink: 0;
  }
  .bar > .find {
    flex-shrink: 1;
    min-width: 110px;
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin-right: 6px;
  }
  h2 {
    margin: 0;
    font-size: var(--t-lg);
    font-weight: 650;
  }
  .count {
    color: var(--text-3);
    font-size: var(--t-sm);
    font-weight: 600;
  }
  .find {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 10px;
    border-radius: var(--r-md);
    background: var(--hover);
    color: var(--text-3);
    width: 190px;
  }
  .find input {
    border: 0;
    background: none;
    outline: none;
    flex: 1;
    min-width: 0;
    color: var(--text);
  }
  .grow {
    flex: 1;
  }
  .btn.ghost {
    background: none;
    border-color: transparent;
    color: var(--text-2);
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .btn.primary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .account {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 30px;
    padding: 0 8px 0 4px;
    border-radius: 15px;
    color: var(--text-2);
  }
  .account:hover {
    background: var(--hover);
    color: var(--text);
  }
  .avatar {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--ink);
    color: #fff;
    font-size: 11px;
    font-weight: 700;
  }
  .who {
    font-size: var(--t-sm);
    font-weight: 600;
  }

  .sync {
    margin: 12px 16px 0;
    padding: 10px 12px;
    border-radius: var(--r-lg);
    background: var(--surface-2);
    border: 1px solid var(--line);
    max-height: 45%;
    overflow-y: auto;
    flex: none;
  }
  .sync.bad {
    border-color: color-mix(in srgb, #e5484d 40%, var(--line));
  }
  .sync-line {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .phase {
    font-weight: 600;
    font-size: var(--t-sm);
  }
  .meter {
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    margin-top: 8px;
    overflow: hidden;
  }
  .meter span {
    display: block;
    height: 100%;
    background: var(--ink);
    transition: width 0.25s var(--ease);
  }
  .warn {
    margin: 6px 0 0;
    font-size: var(--t-sm);
    color: var(--text-2);
  }
  .chips {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 8px;
  }
  .chip {
    font-size: var(--t-xs);
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 10px;
    background: var(--hover);
    color: var(--text-2);
  }
  .chip.ok {
    background: color-mix(in srgb, #30a46c 16%, transparent);
    color: #218358;
  }
  .chip.warn {
    background: color-mix(in srgb, #f5b800 22%, transparent);
    color: #9e6c00;
  }
  .chip.bad {
    background: color-mix(in srgb, #e5484d 16%, transparent);
    color: #ce2c31;
  }
  .results {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .res {
    padding: 8px 10px;
    border-radius: var(--r-md);
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .res-head {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--t-sm);
    min-width: 0;
  }
  .res-head .muted {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .res.paused :global(svg:first-child) {
    color: #c98a00;
  }
  .res.error :global(svg:first-child) {
    color: #e5484d;
  }
  .res.updated :global(svg:first-child),
  .res.cloned :global(svg:first-child) {
    color: #30a46c;
  }
  .files {
    list-style: none;
    margin: 6px 0 0 22px;
    padding: 0;
    font-size: var(--t-sm);
  }
  .files li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 26px;
  }
  .fk {
    flex: none;
    width: 82px;
    color: var(--text-3);
    font-size: var(--t-xs);
  }
  .fp {
    font-family: var(--mono);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .mini {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 7px;
    border-radius: 5px;
    font-size: var(--t-xs);
    color: var(--text-2);
    background: var(--hover);
    flex: none;
  }
  .mini:hover {
    color: var(--text);
    background: var(--sel);
  }
  .note {
    margin: 4px 0 0 22px;
    font-size: var(--t-sm);
  }
  .notice {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 12px 16px 0;
    padding: 10px 12px;
    border-radius: var(--r-lg);
    background: var(--sel);
    font-size: var(--t-sm);
  }
  .notice span {
    flex: 1;
  }

  .list {
    flex: 1;
    overflow-y: auto;
    padding: 8px 8px 16px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 10px 9px 12px;
    border-radius: var(--r-md);
  }
  .row + .row {
    box-shadow: 0 -1px 0 var(--line);
  }
  .row:hover {
    background: var(--hover);
    box-shadow: none;
  }
  .row:hover + .row {
    box-shadow: none;
  }
  .main {
    flex: 1;
    min-width: 0;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .n {
    font-weight: 650;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 0 6px;
    border-radius: 8px;
    font-size: var(--t-xs);
    background: var(--hover);
    color: var(--text-2);
    line-height: 17px;
    flex: none;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
    font-size: var(--t-sm);
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
  }
  .sep {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--text-3);
    flex: none;
  }
  .kind {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex: none;
  }
  .dot.ok {
    background: #30a46c;
  }
  .dot.warn {
    background: #f5b800;
  }
  .dot.info {
    background: var(--ink);
  }
  .dot.muted {
    background: var(--text-3);
  }
  .desc {
    margin-top: 3px;
    font-size: var(--t-sm);
    color: var(--text-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .btn.small {
    height: 26px;
    padding: 0 10px;
    font-size: var(--t-sm);
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .split {
    display: flex;
  }
  .split .btn:first-child {
    border-top-right-radius: 0;
    border-bottom-right-radius: 0;
  }
  .split .caret {
    padding: 0 6px;
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
    border-left: 1px solid color-mix(in srgb, #fff 30%, transparent);
  }
  .stop {
    color: #ce2c31;
  }
  .badbadge {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: #ce2c31;
    font-weight: 600;
  }
  .incoming {
    margin: 0 10px 8px 12px;
    padding: 10px 12px;
    border-radius: var(--r-md);
    background: var(--surface-2);
    border: 1px solid var(--line);
    font-size: var(--t-sm);
  }
  .incoming p {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }
  .inc-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .commits {
    margin: 6px 0;
    padding-left: 18px;
    color: var(--text-2);
  }
  .incoming .files {
    margin: 6px 0 0;
  }
  .err {
    color: #ce2c31;
  }
  .small {
    font-size: var(--t-xs);
  }
  .icon-btn.on {
    background: var(--sel);
    color: var(--ink);
  }
  .empty {
    display: grid;
    place-items: center;
    padding: 60px 20px;
    text-align: center;
    color: var(--text-3);
  }
  .empty p {
    margin: 4px 0;
  }
  .big {
    color: var(--text);
    font-weight: 600;
    font-size: var(--t-lg);
  }
  .spin {
    display: inline-grid;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
