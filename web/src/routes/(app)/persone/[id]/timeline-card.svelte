<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { invalidateAll } from '$app/navigation';
	import PhoneIcon from '@lucide/svelte/icons/phone';
	import PinIcon from '@lucide/svelte/icons/pin';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import ContactLogDialog from '#lib/components/contacts/contact-log-dialog.svelte';
	import { page } from '$app/state';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let {
		personId,
		personName,
		items
	}: { personId: string; personName: string; items: Schemas['TimelineItem'][] } = $props();

	let contactOpen = $state(false);

	let note = $state({ body: '', pinned: false });
	/** `staff`, `author` oppure `role:<id>` per uno dei miei ruoli. */
	let visibility = $state('staff');
	const myRoles = $derived((page.data.me?.roles ?? []) as Schemas['MyRole'][]);
	let pending = $state(false);
	let error = $state<string | null>(null);

	const eventLabel: Record<string, () => string> = {
		'person.created': m.event_person_created,
		'person.updated': m.event_person_updated,
		'person.deleted': m.event_person_deleted,
		'person.restored': m.event_person_restored,
		'person.merged': m.event_person_merged,
		'person.merge_undone': m.event_person_merge_undone,
		'person.deceased': m.event_person_deceased,
		'person.deceased_undone': m.event_person_deceased_undone,
		'guardianship.created': m.event_guardianship_created,
		'guardianship.updated': m.event_guardianship_updated,
		'guardianship.ended': m.event_guardianship_ended,
		'relationship.opened': m.event_relationship_opened,
		'relationship.ended': m.event_relationship_ended
	};
	const when = (iso: string) =>
		new Date(iso).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });

	async function run(action: () => Promise<unknown>) {
		pending = true;
		error = null;
		try {
			await action();
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}

	function add(event: SubmitEvent) {
		event.preventDefault();
		run(async () => {
			const [kind, role] = visibility.split(':');
			await api(`/persons/${personId}/notes`, {
				method: 'POST',
				body: {
					...note,
					visibility: kind as Schemas['Visibility'],
					role_id: role ?? null
				} satisfies Schemas['NoteInput']
			});
			note = { body: '', pinned: false };
			visibility = 'staff';
		});
	}

	const remove = (id: string) => run(() => api(`/notes/${id}`, { method: 'DELETE' }));
	let ask = $state<Confirmation | null>(null);
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.timeline_title()}</h2></Card.Title>
		<Card.Action>
			<Button variant="outline" size="sm" onclick={() => (contactOpen = true)}>
				<PhoneIcon data-icon="inline-start" />
				{m.contacts_log_add()}
			</Button>
		</Card.Action>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		{#if error}<ErrorAlert message={error} />{/if}
		<form class="flex flex-col gap-3" onsubmit={add}>
			<Field.Field>
				<Field.FieldLabel for="note-body" class="sr-only">{m.timeline_note()}</Field.FieldLabel>
				<Textarea
					id="note-body"
					rows={2}
					placeholder={m.timeline_note_placeholder()}
					bind:value={note.body}
				/>
			</Field.Field>
			<div class="flex flex-wrap items-center gap-3">
				<Choice
					size="sm"
					aria-label={m.timeline_visibility()}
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
				<Field.Field orientation="horizontal" class="w-auto">
					<Checkbox id="note-pinned" bind:checked={note.pinned} />
					<Field.FieldLabel for="note-pinned" class="font-normal"
						>{m.timeline_pin()}</Field.FieldLabel
					>
				</Field.Field>
				<Button type="submit" size="sm" class="ml-auto" disabled={pending || !note.body.trim()}>
					{#if pending}<Spinner data-icon="inline-start" />{/if}
					{m.timeline_add()}
				</Button>
			</div>
		</form>

		{#if items.length > 0}
			<ol class="flex flex-col gap-3">
				{#each items as item (item.id)}
					{#if item.body}
						<li class="flex gap-3 rounded-md border bg-card p-3">
							<div class="flex min-w-0 flex-1 flex-col gap-1">
								<p class="text-sm whitespace-pre-line">{item.body}</p>
								<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
									{#if item.pinned}<PinIcon class="size-3" />{/if}
									<span>{item.author ?? m.timeline_someone()} · {when(item.at)}</span>
									{#if item.visibility === 'author'}
										<Badge variant="outline">{m.timeline_visible_author()}</Badge>
									{:else if item.visibility === 'role'}
										<Badge variant="outline">
											{m.timeline_visible_role({ role: item.role_name ?? '' })}
										</Badge>
									{/if}
								</div>
							</div>
							{#if item.mine}
								<Button
									variant="ghost"
									size="icon"
									aria-label={m.timeline_remove()}
									disabled={pending}
									onclick={() => (ask = { title: m.timeline_remove(), run: () => remove(item.id) })}
								>
									<Trash2Icon />
								</Button>
							{/if}
						</li>
					{:else if item.contact}
						<li class="flex flex-col gap-1 rounded-md border bg-card p-3">
							<div class="flex flex-wrap items-center gap-2">
								<Badge variant="secondary">{item.contact.channel_label}</Badge>
								<span class="text-sm font-medium">{item.contact.subject}</span>
							</div>
							{#if item.contact.outcome}
								<p class="text-sm whitespace-pre-line">{item.contact.outcome}</p>
							{/if}
							<span class="text-xs text-muted-foreground">
								{item.author ?? m.timeline_someone()} · {when(item.at)}
							</span>
						</li>
					{:else}
						<li class="flex gap-2 px-3 text-xs text-muted-foreground">
							<span class="font-medium text-foreground">
								{eventLabel[item.event_type ?? '']?.() ?? item.event_type}
							</span>
							<span>{item.author ?? m.timeline_someone()} · {when(item.at)}</span>
						</li>
					{/if}
				{/each}
			</ol>
		{/if}
	</Card.Content>
</Card.Root>

<ContactLogDialog
	bind:open={contactOpen}
	parties={[{ kind: 'person', id: personId, name: personName }]}
/>

<ConfirmDialog bind:confirmation={ask} />
