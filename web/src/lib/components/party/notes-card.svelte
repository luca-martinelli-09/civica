<script lang="ts">
	import PinIcon from '@lucide/svelte/icons/pin';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { invalidateAll } from '$app/navigation';
	import { page } from '$app/state';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Le note degli operatori su una persona, un'organizzazione o una prenotazione, le fissate in cima
	 * (l'API le dà già in quest'ordine). Le modifica, le fissa o le toglie l'autore o un
	 * amministratore (`can_edit`).
	 */
	let {
		path,
		notes
	}: {
		/** Dove si leggono e si aggiungono: `/parties/{id}/notes` o `/bookings/{id}/notes`. */
		path: string;
		notes: Schemas['NoteItem'][];
	} = $props();
	type N = Schemas['NoteItem'];

	const myRoles = $derived((page.data.me?.roles ?? []) as Schemas['MyRole'][]);
	let open = $state(false);
	let editing = $state<N | null>(null);
	let body = $state('');
	let pinned = $state(false);
	/** `staff`, `author` oppure `role:<id>` per uno dei miei ruoli. */
	let visibility = $state('staff');
	let error = $state<string | null>(null);

	function edit(note: N | null) {
		editing = note;
		body = note?.body ?? '';
		pinned = note?.pinned ?? false;
		visibility =
			note?.visibility === 'role' ? `role:${note.role_id}` : (note?.visibility ?? 'staff');
		open = true;
	}

	function input(n: { body: string; pinned: boolean; visibility: string }) {
		const [kind, role] = n.visibility.split(':');
		return {
			body: n.body,
			pinned: n.pinned,
			visibility: kind as Schemas['Visibility'],
			role_id: role ?? null
		} satisfies Schemas['NoteInput'];
	}

	const save = () =>
		editing
			? api(`/notes/${editing.id}`, { method: 'PUT', body: input({ body, pinned, visibility }) })
			: api(path, {
					method: 'POST',
					body: input({ body, pinned, visibility })
				});

	async function togglePin(n: N) {
		error = null;
		try {
			await api(`/notes/${n.id}`, {
				method: 'PUT',
				body: input({
					body: n.body ?? '',
					pinned: !n.pinned,
					visibility: n.visibility === 'role' ? `role:${n.role_id}` : (n.visibility ?? 'staff')
				})
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<PageSection title={m.notes_title()} count={notes.length || undefined}>
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => edit(null)}>
			<PlusIcon data-icon="inline-start" />
			{m.notes_new()}
		</Button>
	{/snippet}
	{#if error}<ErrorAlert message={error} />{/if}
	{#if notes.length === 0}
		<EmptyState title={m.notes_empty()} />
	{:else}
		<ol class="flex flex-col divide-y">
			{#each notes as n (n.id)}
				<li class="flex gap-2 py-3 first:pt-0 last:pb-0">
					<div class="flex min-w-0 flex-1 flex-col gap-1">
						<p class="text-sm break-words whitespace-pre-line">{n.body}</p>
						<p class="text-xs text-muted-foreground">
							{#if n.pinned}
								<PinIcon class="inline size-3 align-[-2px]" aria-label={m.timeline_pin()} />
							{/if}
							{n.author ?? m.timeline_someone()} · {dateTime(n.created_at)}
							{#if n.visibility === 'author'}
								<Badge variant="outline">{m.timeline_visible_author()}</Badge>
							{:else if n.visibility === 'role'}
								<Badge variant="outline">
									{m.timeline_visible_role({ role: n.role_name ?? '' })}
								</Badge>
							{/if}
						</p>
					</div>
					{#if n.can_edit}
						<RowMenu
							name={m.timeline_note()}
							actions={[
								{ label: m.edit(), onselect: () => edit(n) },
								{
									label: n.pinned ? m.notes_unpin() : m.timeline_pin(),
									onselect: () => togglePin(n)
								}
							]}
							remove={{ run: () => api(`/notes/${n.id}`, { method: 'DELETE' }) }}
						/>
					{/if}
				</li>
			{/each}
		</ol>
	{/if}
</PageSection>

<FormDialog bind:open title={editing ? m.notes_edit() : m.notes_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="note-body">{m.timeline_note()}</Field.FieldLabel>
			<Textarea
				id="note-body"
				rows={4}
				required
				placeholder={m.timeline_note_placeholder()}
				bind:value={body}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="note-visibility">{m.timeline_visibility()}</Field.FieldLabel>
			<Choice
				id="note-visibility"
				items={[
					{ value: 'staff', label: m.timeline_visible_staff() },
					{ value: 'author', label: m.timeline_visible_author() },
					...myRoles.map((role) => ({
						value: `role:${role.id}`,
						label: m.timeline_visible_role({ role: role.name })
					}))
				]}
				bind:value={visibility}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="note-pinned" bind:checked={pinned} />
			<Field.FieldLabel for="note-pinned" class="font-normal">{m.timeline_pin()}</Field.FieldLabel>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
