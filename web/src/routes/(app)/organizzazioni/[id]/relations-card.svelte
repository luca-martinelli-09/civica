<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { searchOrganizations } from '#lib/search.js';

	let {
		organization,
		relations
	}: { organization: Schemas['Organization']; relations: Schemas['OrganizationLink'][] } = $props();

	let open = $state(false);
	let types = $state<Schemas['RelationType'][]>([]);
	let error = $state<string | null>(null);
	let type = $state('');
	let picked = $state<ComboItem | null>(null);
	let role = $state('');
	let note = $state('');

	async function add() {
		error = null;
		try {
			// da un'organizzazione si può andare solo verso un'altra organizzazione
			types = (await api<Schemas['RelationType'][]>('/relation-types')).filter(
				(t) => t.active && t.source === 'organization'
			);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			return;
		}
		type = types[0]?.id ?? '';
		picked = null;
		role = '';
		note = '';
		open = true;
	}

	const search = async (q: string, signal: AbortSignal) =>
		(await searchOrganizations(q, signal)).filter((o) => o.value !== organization.id);

	function save() {
		if (!picked) return Promise.reject(new ApiError(400, 'relation.target_mismatch'));
		return api('/organization-relations', {
			method: 'POST',
			body: {
				relation_type_id: type,
				organization_id: organization.id ?? '',
				related_organization_id: picked.value,
				role: role || null,
				note: note || null
			} satisfies Schemas['NewOrganizationRelation']
		});
	}

	async function end(id: string) {
		try {
			await api(`/organization-relations/${id}/end`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.relations_title()}</h2></Card.Title>
		{#if relations.length === 0}<Card.Description>{m.orgs_relations_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if relations.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each relations as r (r.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!r.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							{#if r.other_person_id}
								<a
									class="font-medium underline-offset-4 hover:underline"
									href={resolve('/(app)/persone/[id]', { id: r.other_person_id })}>{r.other_name}</a
								>
							{:else if r.other_organization_id}
								<a
									class="font-medium underline-offset-4 hover:underline"
									href={resolve('/(app)/organizzazioni/[id]', { id: r.other_organization_id })}
									>{r.other_name}</a
								>
							{:else}
								<span class="font-medium">{r.other_name}</span>
							{/if}
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								<Badge variant="secondary">
									{r.direction === 'outgoing'
										? r.type_name
										: m.orgs_relations_incoming({ type: r.type_name })}
								</Badge>
								{#if r.role}<span class="font-medium text-foreground">{r.role}</span>{/if}
								{#if r.note}<span>{r.note}</span>{/if}
							</div>
						</div>
						{#if r.active && r.direction === 'outgoing'}
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.relations_end({ name: r.other_name })}
								onclick={() => end(r.id)}
							>
								<XIcon />
							</Button>
						{/if}
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={add}>
			<PlusIcon data-icon="inline-start" />
			{m.relations_add()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={m.relations_add()} description={organization.name} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="orel-type">{m.relations_type()}</Field.FieldLabel>
			<Choice
				id="orel-type"
				items={types.map((t) => ({ value: t.id, label: t.name }))}
				bind:value={type}
			/>
			{#if types.length === 0}<Field.FieldDescription
					>{m.relations_no_types()}</Field.FieldDescription
				>{/if}
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="orel-search">{m.orgs_search()}</Field.FieldLabel>
			<Combobox id="orel-search" {search} bind:value={picked} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="orel-role">{m.relations_role()}</Field.FieldLabel>
			<Input id="orel-role" bind:value={role} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="orel-note">{m.access_note()}</Field.FieldLabel>
			<Input id="orel-note" bind:value={note} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
