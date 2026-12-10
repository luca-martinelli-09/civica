<script lang="ts" module>
	import type { Contact } from '#lib/components/contacts/contact-picker.svelte';

	/** Cosa aprire: una cosa da fare esistente (`id`) o una nuova, in un progetto o nella lista dell'ente. */
	export type TaskTarget = { id: string | null; projectId: string | null; contacts?: Contact[] };
</script>

<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { invalidateAll } from '$app/navigation';
	import PaperclipIcon from '@lucide/svelte/icons/paperclip';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import ContactLogDialog from '#lib/components/contacts/contact-log-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { ACCEPT, uploadFile } from '#lib/document-files.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import MentionInput from './mention-input.svelte';

	let { target = $bindable() }: { target: TaskTarget | null } = $props();

	let detail = $state<Schemas['TaskDetail'] | null>(null);
	let statuses = $state<Schemas['Status'][]>([]);
	let projects = $state<Schemas['ProjectSummary'][]>([]);
	let logs = $state<Schemas['ContactLog'][]>([]);
	let archived = $state(false);
	let projectName = $state<string | null>(null);
	let title = $state('');
	let description = $state('');
	let statusId = $state('');
	let dueOn = $state('');
	let projectId = $state('');
	let contacts = $state<Contact[]>([]);
	let assignees = $state<Schemas['Named'][]>([]);
	let error = $state<string | null>(null);
	let busy = $state(false);
	let fileInput = $state<HTMLInputElement | null>(null);
	let logOpen = $state(false);
	let logParties = $state<Contact[]>([]);
	let logOnClose = $state(false);

	const isNew = $derived(target?.id === null);
	const failed = (e: unknown) =>
		e instanceof ApiError
			? [e.message, e.detail].filter(Boolean).join(' ')
			: e instanceof UserError
				? e.message
				: m.error_internal();
	// email e telefono principali più i punti di contatto, senza ripetere lo stesso recapito
	const reach = (c: Schemas['ContactDetail']) => [
		...new Set(
			[c.phone, c.email, ...c.contact_points.map((p) => p.value)].filter((v): v is string => !!v)
		)
	];
	const day = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), { dateStyle: 'medium' });

	async function loadStatuses(project: string) {
		if (project) {
			const p = await api<Schemas['ProjectDetail']>(`/projects/${project}`);
			[statuses, archived, projectName] = [p.statuses, p.archived, p.name];
		} else {
			// con solo `person.write` gli stati dell'ente non si leggono: lo stato lo sceglie il server
			[statuses, archived, projectName] = [
				await api<Schemas['Status'][]>('/task-statuses').catch(() => []),
				false,
				null
			];
		}
		if (!statuses.some((s) => s.id === statusId)) statusId = statuses[0]?.id ?? '';
	}

	async function load(t: TaskTarget) {
		const d = t.id ? await api<Schemas['TaskDetail']>(`/tasks/${t.id}`) : null;
		detail = d;
		title = d?.title ?? '';
		description = d?.description ?? '';
		dueOn = d?.due_on ?? '';
		statusId = d?.status_id ?? '';
		projectId = d ? (d.project_id ?? '') : (t.projectId ?? '');
		assignees = d?.assignees ?? [];
		contacts = d
			? d.contacts.map((c) => ({ kind: c.kind as Contact['kind'], id: c.id, name: c.name }))
			: [...(t.contacts ?? [])];
		logs = t.id ? await api<Schemas['ContactLog'][]>(`/contact-logs?task_id=${t.id}`) : [];
		projects =
			t.id || t.projectId
				? []
				: await api<Schemas['ProjectSummary'][]>('/projects').catch(() => []);
		if (d) {
			// gli stati arrivano con la cosa da fare: l'assegnato non ha `project.read`
			// l'archiviazione è solo un avviso: il server rifiuta comunque le scritture
			[statuses, projectName, archived] = [d.statuses, d.project_name ?? null, d.archived];
		} else await loadStatuses(projectId);
	}

	$effect(() => {
		const t = target;
		if (!t) return;
		error = null;
		detail = null;
		load(t).catch((e) => (error = failed(e)));
	});

	function addAssignee(p: Schemas['PersonRow']) {
		if (!assignees.some((a) => a.id === p.id))
			assignees = [...assignees, { id: p.id, name: `${p.first_name} ${p.last_name}` }];
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			const body = {
				title,
				description: description || null,
				due_on: dueOn || null,
				project_id: projectId || null,
				status_id: statusId || null,
				assignees: assignees.map((a) => a.id),
				persons: contacts.filter((c) => c.kind === 'person').map((c) => c.id),
				organizations: contacts.filter((c) => c.kind === 'organization').map((c) => c.id)
			} satisfies Schemas['TaskInput'];
			if (target?.id) await api(`/tasks/${target.id}`, { method: 'PUT', body });
			else await api('/tasks', { method: 'POST', body });
			// spostata in attesa o chiusa: si propone di registrare il contatto avuto
			const was = detail?.status_id;
			const category = statuses.find((s) => s.id === statusId)?.category;
			if (was && was !== statusId && category !== 'open' && contacts.length > 0) {
				logParties = contacts;
				logOnClose = true;
				logOpen = true;
			}
			target = null;
			await invalidateAll();
		} catch (e) {
			error = failed(e);
		} finally {
			busy = false;
		}
	}

	async function remove() {
		busy = true;
		error = null;
		try {
			await api(`/tasks/${target!.id}`, { method: 'DELETE' });
			target = null;
			await invalidateAll();
		} catch (e) {
			error = failed(e);
		} finally {
			busy = false;
		}
	}

	async function attach() {
		const file = fileInput?.files?.[0];
		if (!file || !target?.id) return;
		error = null;
		try {
			await uploadFile(`/tasks/${target.id}/files`, file, 'POST');
			detail = await api<Schemas['TaskDetail']>(`/tasks/${target.id}`);
		} catch (e) {
			error = failed(e);
		} finally {
			if (fileInput) fileInput.value = '';
		}
	}

	async function detach(id: string) {
		error = null;
		try {
			await api(`/task-files/${id}`, { method: 'DELETE' });
			detail = await api<Schemas['TaskDetail']>(`/tasks/${target!.id}`);
		} catch (e) {
			error = failed(e);
		}
	}
	let ask = $state<Confirmation | null>(null);
</script>

<Dialog.Root open={target !== null} onOpenChange={(o) => !o && (target = null)}>
	<Dialog.Content class="flex max-h-[90svh] flex-col gap-4 overflow-y-auto sm:max-w-2xl">
		<Dialog.Header>
			<Dialog.Title>{isNew ? m.tasks_new() : m.tasks_edit()}</Dialog.Title>
			<Dialog.Description>
				{projectName ?? m.tasks_no_project()}
			</Dialog.Description>
		</Dialog.Header>
		<form class="flex flex-col gap-4" onsubmit={save}>
			{#if error}<ErrorAlert message={error} />{/if}
			{#if archived}<p class="text-sm text-muted-foreground">{m.error_project_archived()}</p>{/if}
			<Field.FieldGroup>
				<Field.Field>
					<Field.FieldLabel for="task-title">{m.tasks_title()}</Field.FieldLabel>
					<MentionInput id="task-title" required bind:value={title} bind:contacts />
					<Field.FieldDescription>{m.tasks_title_hint()}</Field.FieldDescription>
				</Field.Field>
				{#if projects.length > 0}
					<Field.Field>
						<Field.FieldLabel for="task-project">{m.tasks_project()}</Field.FieldLabel>
						<Choice
							id="task-project"
							items={[
								{ value: '', label: m.tasks_no_project() },
								...projects.map((p) => ({ value: p.id, label: p.name }))
							]}
							bind:value={projectId}
							onchange={(v) => loadStatuses(v).catch((e) => (error = failed(e)))}
						/>
					</Field.Field>
				{/if}
				<Field.Field>
					<Field.FieldLabel for="task-description">{m.tasks_description()}</Field.FieldLabel>
					<Textarea id="task-description" rows={3} bind:value={description} />
				</Field.Field>
				<div class="grid gap-4 sm:grid-cols-2">
					{#if statuses.length > 0}
						<Field.Field>
							<Field.FieldLabel for="task-status">{m.tasks_status()}</Field.FieldLabel>
							<Choice
								id="task-status"
								items={statuses.map((s) => ({ value: s.id, label: s.name }))}
								bind:value={statusId}
							/>
						</Field.Field>
					{/if}
					<Field.Field>
						<Field.FieldLabel for="task-due">{m.tasks_due()}</Field.FieldLabel>
						<Input id="task-due" type="date" bind:value={dueOn} />
					</Field.Field>
				</div>
				<Field.Field>
					<PersonPicker
						id="task-assignees"
						label={m.tasks_assignees()}
						bind:person={() => null, (p) => p && addAssignee(p)}
					/>
					{#if assignees.length > 0}
						<div class="flex flex-wrap gap-1">
							{#each assignees as a (a.id)}
								<Badge variant="secondary" class="gap-1">
									{a.name}
									<Button
										type="button"
										variant="ghost"
										size="icon"
										class="size-4"
										aria-label={m.contacts_log_party_remove({ name: a.name })}
										onclick={() => (assignees = assignees.filter((x) => x !== a))}
									>
										<XIcon class="size-3" />
									</Button>
								</Badge>
							{/each}
						</div>
					{/if}
				</Field.Field>
			</Field.FieldGroup>

			{#if detail && detail.contacts.some((c) => reach(c).length > 0)}
				<ul class="flex flex-col gap-1 text-sm">
					{#each detail.contacts.filter((c) => reach(c).length > 0) as c (c.id)}
						<li>
							<span class="font-medium">{c.name}</span>
							<span class="text-muted-foreground">{reach(c).join(' · ')}</span>
						</li>
					{/each}
				</ul>
			{/if}

			<div class="flex flex-wrap items-center justify-end gap-2">
				{#if !isNew}
					<Button
						type="button"
						variant="ghost"
						class="mr-auto text-destructive"
						disabled={busy || archived}
						onclick={() => (ask = { title: m.tasks_delete(), detail: title, run: remove })}
					>
						<Trash2Icon data-icon="inline-start" />
						{m.tasks_delete()}
					</Button>
				{/if}
				<Button type="button" variant="ghost" onclick={() => (target = null)}>{m.cancel()}</Button>
				<Button type="submit" disabled={busy || archived}>
					{#if busy}<Spinner data-icon="inline-start" />{/if}
					{m.save()}
				</Button>
			</div>
		</form>

		{#if detail}
			<section class="flex flex-col gap-2" aria-labelledby="task-files-title">
				<h3 id="task-files-title" class="text-sm font-medium">{m.tasks_files()}</h3>
				<ul class="flex flex-col gap-1 text-sm">
					{#each detail.files as f (f.id)}
						<li class="flex items-center gap-2">
							<!-- eslint-disable svelte/no-navigation-without-resolve -- file dell'API, non una pagina -->
							<a
								class="flex-1 truncate underline-offset-4 hover:underline"
								href="/api/task-files/{f.id}"
								target="_blank"
								rel="noopener">{f.file_name}</a
							>
							<!-- eslint-enable svelte/no-navigation-without-resolve -->
							{#if !archived}
								<Button
									variant="ghost"
									size="icon-sm"
									aria-label={m.tasks_file_remove({ name: f.file_name })}
									onclick={() =>
										(ask = {
											title: m.tasks_file_remove({ name: f.file_name }),
											run: () => detach(f.id)
										})}
								>
									<Trash2Icon />
								</Button>
							{/if}
						</li>
					{/each}
				</ul>
				{#if !archived}
					<input
						bind:this={fileInput}
						type="file"
						accept={ACCEPT}
						class="hidden"
						onchange={attach}
					/>
					<Button variant="outline" size="sm" class="w-fit" onclick={() => fileInput?.click()}>
						<PaperclipIcon data-icon="inline-start" />
						{m.docs_file_attach()}
					</Button>
				{/if}
			</section>

			<section class="flex flex-col gap-2" aria-labelledby="task-logs-title">
				<h3 id="task-logs-title" class="text-sm font-medium">{m.tasks_logs()}</h3>
				<ul class="flex flex-col gap-2 text-sm">
					{#each logs as l (l.id)}
						<li class="rounded-md border p-2">
							<span class="font-medium">{l.subject}</span>
							<span class="block text-xs text-muted-foreground">
								{[l.channel_label, day(l.contacted_on), l.parties.map((p) => p.name).join(', ')]
									.filter(Boolean)
									.join(' · ')}
							</span>
							{#if l.outcome}<span class="block whitespace-pre-line">{l.outcome}</span>{/if}
						</li>
					{/each}
				</ul>
				{#if !archived && contacts.length > 0}
					<Button
						variant="outline"
						size="sm"
						class="w-fit"
						onclick={() => {
							logParties = contacts;
							logOnClose = false;
							logOpen = true;
						}}
					>
						{m.contacts_log_add()}
					</Button>
				{/if}
			</section>
		{/if}
	</Dialog.Content>
</Dialog.Root>

<ContactLogDialog
	bind:open={logOpen}
	parties={logParties}
	taskId={detail?.id ?? null}
	defaultSubject={title}
	cancelLabel={logOnClose ? m.tasks_skip() : m.cancel()}
/>

<ConfirmDialog bind:confirmation={ask} />
