<script lang="ts">
  import { Download, LoaderCircle, Check, CircleAlert, ClipboardCopy, Link2, FolderOpen, Upload, TriangleAlert, FileText } from "@lucide/svelte";
  import Modal from "./Modal.svelte";
  import { api } from "../api";
  import { size as fmtSize } from "../fmt";
  import { openTab, toast } from "../store.svelte";
  import { copyAndOpenChatGPT, loadHealth, proj, refresh } from "../projects/store.svelte";
  import { papi, type Applied, type Repo, type UploadPlan } from "../projects/api";

  const d = $derived(proj.dialog);
  const close = () => (proj.dialog = null);
  const nameOf = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

  // ------------------------------------------------------------ Add project
  let addTab = $state<"mine" | "link">("mine");
  let repos = $state<Repo[] | null>(null);
  let reposError = $state("");
  let link = $state("");
  let cloning = $state(new Set<string>());

  $effect(() => {
    if (d?.kind !== "add") return;
    repos = null;
    reposError = "";
    papi.notDownloaded().then((r) => (repos = r)).catch((e) => (reposError = String(e)));
  });

  async function cloneIt(url: string, key: string) {
    cloning = new Set([...cloning, key]);
    try {
      const path = await papi.clone(url);
      toast(`Downloaded ${nameOf(path)}`);
      repos = repos?.filter((r) => r.url !== url && r.fullName !== key) ?? null;
      if (key === "link") link = "";
      refresh(true);
    } catch (e) {
      toast(String(e), "error");
    } finally {
      cloning = new Set([...cloning].filter((x) => x !== key));
    }
  }

  // ------------------------------------------------------------ Upload
  let upProject = $state("");
  let upSub = $state("");
  let upMsg = $state("");
  let plan = $state<UploadPlan | null>(null);
  let planError = $state("");
  let planning = $state(false);
  let uploading = $state(false);
  let upLog = $state<string[]>([]);
  let upDone = $state<{ msg: string; link: string } | null>(null);
  let planTimer: ReturnType<typeof setTimeout>;

  $effect(() => {
    if (d?.kind !== "upload") return;
    upProject = d.path ?? "";
    upSub = "";
    upMsg = "";
    upLog = [];
    upDone = null;
    plan = null;
  });

  const upItems = $derived(d?.kind === "upload" ? (d.items.length ? d.items : upProject ? [upProject] : []) : []);

  $effect(() => {
    if (d?.kind !== "upload" || !upProject || !upItems.length) return;
    void upSub;
    clearTimeout(planTimer);
    planTimer = setTimeout(async () => {
      planning = true;
      planError = "";
      try {
        plan = await papi.uploadPreview(upProject, upItems, upSub);
      } catch (e) {
        plan = null;
        planError = String(e);
      } finally {
        planning = false;
      }
    }, 250);
  });

  async function doUpload() {
    uploading = true;
    upLog = [];
    upDone = null;
    try {
      const [msg, lnk] = await papi.upload(upProject, upItems, upSub, upMsg, (l) => (upLog = [...upLog, l]));
      upDone = { msg, link: lnk };
      refresh();
    } catch (e) {
      upLog = [...upLog, String(e)];
      toast(String(e), "error");
    } finally {
      uploading = false;
    }
  }

  // ------------------------------------------------------------ ChatGPT fix
  let fixStep = $state<1 | 2>(1);
  let reply = $state("");
  let applied = $state<Applied[] | null>(null);
  let fixCount = $state(0);
  let busy = $state(false);

  $effect(() => {
    if (d?.kind !== "fix") return;
    fixStep = 1;
    reply = "";
    applied = null;
    fixCount = 0;
  });

  async function copyFixPrompt() {
    if (d?.kind !== "fix") return;
    busy = true;
    try {
      let prompt: string;
      if (d.path) prompt = await papi.fixPrompt(d.path);
      else {
        const [p, n] = await papi.fixBatchPrompt();
        prompt = p;
        fixCount = n;
        if (!n) {
          toast("Nothing is failing right now.");
          return;
        }
      }
      if (await copyAndOpenChatGPT(prompt)) fixStep = 2;
    } catch (e) {
      toast(String(e), "error");
    } finally {
      busy = false;
    }
  }

  async function checkReply(save: boolean) {
    if (d?.kind !== "fix") return;
    busy = true;
    try {
      applied = await papi.applyReply(reply, d.path, save);
      if (save) {
        const n = applied.filter((a) => a.ok).length;
        toast(n === 1 ? "Saved the new Play setup" : `Saved ${n} Play setups`);
        await loadHealth();
        refresh();
        close();
      }
    } catch (e) {
      applied = null;
      toast(String(e), "error");
    } finally {
      busy = false;
    }
  }

  // ------------------------------------------------------------ Share
  let picks = $state(new Set<string>());
  let device = $state("windows");
  let note = $state("");
  let shareStep = $state<1 | 2>(1);
  let shareReply = $state("");
  let saved = $state<{ page: string; zip: string | null } | null>(null);

  const sp = $derived(d?.kind === "share" ? proj.list.find((p) => p.path === d.path) : undefined);
  const sl = $derived(sp?.slug ? proj.links[sp.slug] : undefined);
  const options = $derived.by(() => {
    const o: { key: string; label: string; sub: string; url: string; warn?: string }[] = [];
    if (sl?.homepage) o.push({ key: "website", label: "Website", sub: sl.homepage, url: sl.homepage });
    if (sl?.pages && sl.pages.replace(/\/$/, "") !== (sl.homepage ?? "").replace(/\/$/, "")) o.push({ key: "pages", label: "GitHub Pages site", sub: sl.pages, url: sl.pages });
    if (sl?.release) o.push({ key: "release", label: "Download the latest release", sub: sl.release, url: sl.release, warn: sl.private ? "Private repository: other people can't download its releases." : undefined });
    if (sl?.repo) o.push({ key: "code", label: "The code on GitHub", sub: sl.repo, url: sl.repo, warn: sl.private ? "Private repository: only people you invite can see it." : undefined });
    o.push({ key: "zip", label: "The whole project as a zip", sub: "Made from your copy, without dependencies, build output, .git or secrets. You send it with the page.", url: "" });
    return o;
  });

  $effect(() => {
    if (d?.kind !== "share") return;
    const first = options.find((o) => !o.warn);
    picks = new Set(first ? [first.key] : ["zip"]);
    device = "windows";
    note = "";
    shareStep = 1;
    shareReply = "";
    saved = null;
  });

  async function copySharePrompt() {
    if (d?.kind !== "share") return;
    busy = true;
    try {
      const chosen = options.filter((o) => picks.has(o.key)).map((o) => [o.key, o.url] as [string, string]);
      const prompt = await papi.sharePrompt(d.path, chosen, device, note, !!sl?.private);
      if (await copyAndOpenChatGPT(prompt)) shareStep = 2;
    } catch (e) {
      toast(String(e), "error");
    } finally {
      busy = false;
    }
  }

  async function saveShare() {
    if (d?.kind !== "share") return;
    busy = true;
    try {
      const page = await papi.shareSave(d.path, shareReply);
      const zip = picks.has("zip") ? await papi.shareZip(d.path) : null;
      saved = { page, zip };
    } catch (e) {
      toast(String(e), "error");
    } finally {
      busy = false;
    }
  }

  const statusWord = { new: "new", modified: "changed", unchanged: "same" } as const;
</script>

{#if d?.kind === "add"}
  <Modal title="Add a project" width={560} onclose={close}>
    <div class="tabs">
      <button class:on={addTab === "mine"} onclick={() => (addTab = "mine")}>Your repositories</button>
      <button class:on={addTab === "link"} onclick={() => (addTab = "link")}>From a link</button>
    </div>
    {#if addTab === "mine"}
      {#if reposError}
        <p class="err"><CircleAlert size={14} /> {reposError}</p>
      {:else if !repos}
        <p class="muted center"><span class="spin"><LoaderCircle size={16} /></span> Asking GitHub…</p>
      {:else if !repos.length}
        <p class="muted center">Every one of your repositories is already in your projects folder.</p>
      {:else}
        <p class="muted small">On GitHub but not on this computer yet:</p>
        <ul class="repos">
          {#each repos as r (r.fullName)}
            <li>
              <span class="rn">{r.name}</span>
              <span class="muted small">{r.branch}</span>
              <span class="grow"></span>
              <button class="btn small" disabled={cloning.has(r.fullName)} onclick={() => cloneIt(r.url, r.fullName)}>
                {#if cloning.has(r.fullName)}<span class="spin"><LoaderCircle size={12} /></span>{:else}<Download size={12} />{/if} Download
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    {:else}
      <label class="lbl" for="clone-link">GitHub link</label>
      <div class="rowin">
        <input id="clone-link" class="field" placeholder="https://github.com/owner/name" bind:value={link} data-autofocus onkeydown={(e) => e.key === "Enter" && link.trim() && cloneIt(link, "link")} />
        <button class="btn primary" disabled={!link.trim() || cloning.has("link")} onclick={() => cloneIt(link, "link")}>
          {#if cloning.has("link")}<span class="spin"><LoaderCircle size={14} /></span>{:else}<Link2 size={14} />{/if} Download
        </button>
      </div>
      <p class="muted small">Downloads into your projects folder ({proj.config?.root}).</p>
    {/if}
  </Modal>
{:else if d?.kind === "upload"}
  <Modal title={d.items.length ? `Upload ${d.items.length === 1 ? nameOf(d.items[0]) : `${d.items.length} items`} to GitHub` : `Upload ${nameOf(upProject)}'s changes`} width={620} onclose={close}>
    {#if d.items.length}
      <label class="lbl" for="up-proj">Project</label>
      <select id="up-proj" class="field" bind:value={upProject}>
        <option value="" disabled>Choose a project</option>
        {#each proj.list as p (p.path)}<option value={p.path}>{p.name}</option>{/each}
      </select>
      <label class="lbl" for="up-sub">Put them in this folder of the project <span class="muted">(optional)</span></label>
      <input id="up-sub" class="field" placeholder="for example docs/images" bind:value={upSub} />
    {/if}
    <label class="lbl" for="up-msg">Description of the change</label>
    <input id="up-msg" class="field" placeholder="Upload files via Quill" bind:value={upMsg} />

    <div class="plan">
      {#if planning}
        <p class="muted"><span class="spin"><LoaderCircle size={14} /></span> Working out what would change…</p>
      {:else if planError}
        <p class="err"><CircleAlert size={14} /> {planError}</p>
      {:else if plan}
        <div class="counts">
          <span class="chip ok">{plan.new} new</span>
          <span class="chip info">{plan.modified} changed</span>
          <span class="chip">{plan.unchanged} the same</span>
          <span class="muted small">{fmtSize(plan.bytes)} to send · {plan.branch}</span>
        </div>
        {#each plan.warnings as w}<p class="warn"><TriangleAlert size={13} /> {w}</p>{/each}
        {#if plan.files.length}
          <ul class="pfiles">
            {#each plan.files.slice(0, 300) as f (f.path)}
              <li class:same={f.status === "unchanged"}><span class="st {f.status}">{statusWord[f.status]}</span><span class="fp">{f.path}</span></li>
            {/each}
            {#if plan.files.length > 300 || plan.filesTruncated}<li class="muted">…and more</li>{/if}
          </ul>
        {/if}
        {#if plan.excludedCount}
          <p class="muted small">Left out on purpose ({plan.excludedCount}): {plan.excluded.slice(0, 8).join(", ")}{plan.excludedCount > 8 ? "…" : ""}</p>
        {/if}
      {/if}
    </div>
    {#if upLog.length}
      <pre class="log">{upLog.join("\n")}</pre>
    {/if}
    {#if upDone}
      <p class="good"><Check size={14} /> {upDone.msg}</p>
    {/if}
    {#snippet footer()}
      {#if upDone?.link}<button class="btn" onclick={() => api.open(upDone!.link)}>See it on GitHub</button>{/if}
      <span class="grow"></span>
      <button class="btn" onclick={close}>{upDone ? "Done" : "Cancel"}</button>
      {#if !upDone}
        <button class="btn primary" disabled={uploading || !plan || plan.new + plan.modified === 0} onclick={doUpload}>
          {#if uploading}<span class="spin"><LoaderCircle size={14} /></span>{:else}<Upload size={14} />{/if}
          Upload {plan ? plan.new + plan.modified : ""}
        </button>
      {/if}
    {/snippet}
  </Modal>
{:else if d?.kind === "fix"}
  <Modal title={d.path ? `Fix Play for ${nameOf(d.path)}` : "Fix failing projects with ChatGPT"} width={600} onclose={close}>
    <ol class="steps">
      <li class:now={fixStep === 1}>
        <b>Copy the prompt and open ChatGPT.</b>
        <span class="muted">It describes {d.path ? "the project" : "every failing project (up to 8)"}: its files, what was tried and what went wrong. Secrets like .env files and keys are left out.</span>
        <button class="btn primary small" disabled={busy} onclick={copyFixPrompt}><ClipboardCopy size={13} /> Copy prompt and open ChatGPT</button>
      </li>
      <li class:now={fixStep === 2}>
        <b>Paste ChatGPT's reply here.</b>
        <textarea class="field reply" placeholder="Paste the whole reply (the JSON block)" bind:value={reply} oninput={() => (applied = null)}></textarea>
      </li>
    </ol>
    {#if applied}
      <ul class="applied">
        {#each applied as a (a.name)}
          <li class:bad={!a.ok}>
            <div class="ah">{#if a.ok}<Check size={14} />{:else}<CircleAlert size={14} />{/if} <b>{a.name}</b>{#if a.ok}<span class="muted"> · Play will run: {a.label}{a.detail ? ` (${a.detail})` : ""}</span>{/if}</div>
            {#if a.cannotRun}<p class="small">ChatGPT couldn't tell how to run it: {a.cannotRun}</p>{/if}
            {#each a.questions as q}<p class="small muted">• {q}</p>{/each}
            {#each a.errors as e}<p class="small err">{e}</p>{/each}
            {#each a.warnings as w}<p class="small warn">{w}</p>{/each}
          </li>
        {/each}
      </ul>
    {/if}
    {#snippet footer()}
      <span class="grow"></span>
      <button class="btn" onclick={close}>Cancel</button>
      {#if !applied || !applied.some((a) => a.ok)}
        <button class="btn primary" disabled={!reply.trim() || busy} onclick={() => checkReply(false)}>Check the reply</button>
      {:else}
        <button class="btn primary" disabled={busy} onclick={() => checkReply(true)}>Save {applied.filter((a) => a.ok).length === 1 ? "this setup" : `${applied.filter((a) => a.ok).length} setups`}</button>
      {/if}
    {/snippet}
  </Modal>
{:else if d?.kind === "share"}
  <Modal title="Share {sp?.name ?? nameOf(d.path)}" width={600} onclose={close}>
    {#if saved}
      <p class="good"><Check size={14} /> Saved in “_Share pages” in your projects folder. Send {saved.zip ? "the page and the zip" : "the page"} to anyone.</p>
      <div class="savedrow">
        <button class="btn" onclick={() => api.open(saved!.page)}><FileText size={13} /> Open the page</button>
        <button class="btn" onclick={() => openTab(saved!.page.replace(/[\\/][^\\/]+$/, ""))}><FolderOpen size={13} /> Show the folder</button>
      </div>
    {:else}
      <p class="muted small">Quill writes a prompt with every real link it knows, and ChatGPT turns it into one friendly page that walks a non-technical person through getting it.</p>
      <div class="lbl">What to share</div>
      <ul class="opts">
        {#each options as o (o.key)}
          <li>
            <label>
              <input type="checkbox" checked={picks.has(o.key)} onchange={(e) => { const n = new Set(picks); if (e.currentTarget.checked) n.add(o.key); else n.delete(o.key); picks = n; }} />
              <span><b>{o.label}</b><br /><span class="muted small">{o.sub}</span>{#if o.warn}<br /><span class="small warn">{o.warn}</span>{/if}</span>
            </label>
          </li>
        {/each}
      </ul>
      <div class="two">
        <div>
          <label class="lbl" for="sh-dev">They'll use it on</label>
          <select id="sh-dev" class="field" bind:value={device}>
            <option value="windows">A Windows PC</option>
            <option value="mac">A Mac</option>
            <option value="phone">A phone or tablet</option>
            <option value="any">Not sure</option>
          </select>
        </div>
        <div>
          <label class="lbl" for="sh-note">A note for ChatGPT <span class="muted">(optional)</span></label>
          <input id="sh-note" class="field" placeholder="for example: it's for my students" bind:value={note} />
        </div>
      </div>
      {#if shareStep === 2}
        <label class="lbl" for="sh-reply">Paste ChatGPT's reply (the HTML)</label>
        <textarea id="sh-reply" class="field reply" bind:value={shareReply}></textarea>
      {/if}
    {/if}
    {#snippet footer()}
      <span class="grow"></span>
      <button class="btn" onclick={close}>{saved ? "Done" : "Cancel"}</button>
      {#if !saved}
        {#if shareStep === 1}
          <button class="btn primary" disabled={!picks.size || busy} onclick={copySharePrompt}><ClipboardCopy size={13} /> Copy prompt and open ChatGPT</button>
        {:else}
          <button class="btn" disabled={busy} onclick={copySharePrompt}>Copy the prompt again</button>
          <button class="btn primary" disabled={!shareReply.trim() || busy} onclick={saveShare}>
            {#if busy}<span class="spin"><LoaderCircle size={13} /></span>{/if} Save the page{picks.has("zip") ? " and zip" : ""}
          </button>
        {/if}
      {/if}
    {/snippet}
  </Modal>
{/if}

<style>
  .tabs {
    display: flex;
    gap: 4px;
    margin-bottom: 12px;
    padding: 3px;
    background: var(--hover);
    border-radius: var(--r-md);
    width: fit-content;
  }
  .tabs button {
    height: 28px;
    padding: 0 12px;
    border-radius: 6px;
    font-size: var(--t-sm);
    color: var(--text-2);
  }
  .tabs button.on {
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.08);
  }
  .repos {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 340px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--r-md);
  }
  .repos li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px 6px 12px;
  }
  .repos li + li {
    border-top: 1px solid var(--line);
  }
  .rn {
    font-weight: 600;
  }
  .grow {
    flex: 1;
  }
  .lbl {
    display: block;
    font-size: var(--t-sm);
    font-weight: 600;
    color: var(--text-2);
    margin: 10px 0 5px;
  }
  .field {
    width: 100%;
    height: 32px;
    padding: 0 10px;
    border-radius: var(--r-md);
    border: 1px solid var(--line);
    background: var(--surface);
    user-select: text;
    -webkit-user-select: text;
  }
  .reply {
    height: 140px;
    padding: 8px 10px;
    font-family: var(--mono);
    font-size: 12px;
    resize: vertical;
    margin-top: 6px;
  }
  .rowin {
    display: flex;
    gap: 8px;
  }
  .small {
    font-size: var(--t-sm);
  }
  .center {
    text-align: center;
    padding: 24px 0;
  }
  .err,
  .warn,
  .good {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 6px 0;
    font-size: var(--t-sm);
  }
  .err {
    color: #ce2c31;
  }
  .warn {
    color: #9e6c00;
  }
  .good {
    color: #218358;
    font-weight: 600;
  }
  .plan {
    margin-top: 12px;
  }
  .counts {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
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
  .chip.info {
    background: var(--sel);
    color: var(--ink);
  }
  .pfiles {
    list-style: none;
    margin: 8px 0;
    padding: 4px 0;
    max-height: 220px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--r-md);
    font-size: var(--t-sm);
  }
  .pfiles li {
    display: flex;
    gap: 8px;
    padding: 2px 10px;
  }
  .pfiles li.same {
    opacity: 0.55;
  }
  .st {
    width: 58px;
    flex: none;
    font-size: var(--t-xs);
    color: var(--text-3);
  }
  .st.new {
    color: #218358;
  }
  .st.modified {
    color: var(--ink);
  }
  .fp {
    font-family: var(--mono);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .log {
    margin: 8px 0 0;
    padding: 8px 10px;
    max-height: 140px;
    overflow: auto;
    background: var(--hover);
    border-radius: var(--r-md);
    font-size: 12px;
    white-space: pre-wrap;
  }
  .steps {
    margin: 0;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .steps li.now b {
    color: var(--ink);
  }
  .steps li > * {
    display: block;
  }
  .steps .btn {
    margin-top: 8px;
    display: inline-flex;
  }
  .applied {
    list-style: none;
    padding: 0;
    margin: 12px 0 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .applied li {
    padding: 8px 10px;
    border-radius: var(--r-md);
    border: 1px solid var(--line);
  }
  .applied li.bad {
    border-color: color-mix(in srgb, #e5484d 35%, var(--line));
  }
  .applied .ah {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .applied p {
    margin: 4px 0 0 20px;
  }
  .opts {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .opts label {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 6px 8px;
    border-radius: var(--r-md);
  }
  .opts label:hover {
    background: var(--hover);
  }
  .opts input {
    margin-top: 3px;
    accent-color: var(--ink);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  .savedrow {
    display: flex;
    gap: 8px;
    margin-top: 10px;
  }
  .btn.small {
    height: 26px;
    padding: 0 10px;
    font-size: var(--t-sm);
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .btn.primary,
  .btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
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
