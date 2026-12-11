<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import { longDate as day } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Avvisi: un solo amministratore, mandati in scadenza, persone da invitare. */
	let { warnings }: { warnings: Schemas['GovernanceWarnings'] } = $props();

	type Invite = Schemas['GovernanceWarnings']['people_to_invite'][number];
	const columns: Column<Invite>[] = [
		{ label: m.gov_person(), cell: personCell, primary: true },
		{ label: m.gov_role(), cell: roleCell }
	];
</script>

{#snippet personCell(o: Invite)}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
	<a
		class="underline-offset-2 hover:underline"
		href={`${resolve('/(app)/persone/[id]', { id: o.person_id })}?sezione=accesso`}
		>{o.person_name}</a
	>
{/snippet}
{#snippet roleCell(o: Invite)}{o.role_label}{/snippet}

{#if warnings.single_admin}
	<Alert.Root variant="destructive">
		<Alert.Title>{m.gov_single_admin()}</Alert.Title>
		<Alert.Description>{m.gov_single_admin_hint()}</Alert.Description>
	</Alert.Root>
{/if}

{#if warnings.terms_ending.length || warnings.people_to_invite.length}
	<Card.Root>
		<Card.Header><Card.Title><h2>{m.gov_warnings()}</h2></Card.Title></Card.Header>
		<Card.Content class="flex flex-col gap-4 text-sm">
			{#each warnings.terms_ending as o (o.id)}
				<p>
					{m.gov_term_ending({
						name: o.person_name,
						role: o.role_label,
						date: day(o.term_ends_on ?? '')
					})}
				</p>
			{/each}
			{#if warnings.people_to_invite.length}
				<section class="flex flex-col gap-1">
					<h3 class="font-medium">{m.gov_to_invite()}</h3>
					<DataTable
						rows={warnings.people_to_invite}
						key={(o) => o.office_id}
						name={(o) => o.person_name}
						label={m.gov_to_invite()}
						{columns}
					/>
				</section>
			{/if}
		</Card.Content>
	</Card.Root>
{/if}
