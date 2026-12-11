<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ContactLogDialog from '#lib/components/contacts/contact-log-dialog.svelte';
	import type { Contact } from '#lib/components/contacts/contact-picker.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** I contatti registrati con la persona o l'organizzazione, da correggere o togliere dal menu ⋯. */
	let { party, logs }: { party: Contact; logs: Schemas['ContactLog'][] } = $props();
	type L = Schemas['ContactLog'];

	let open = $state(false);
	let editing = $state<L | null>(null);
	function edit(log: L | null) {
		editing = log;
		open = true;
	}

	/** Gli altri coinvolti, oltre alla scheda che si sta guardando. */
	const others = (l: L) =>
		l.parties
			.filter((p) => (p.person_id ?? p.organization_id) !== party.id)
			.map((p) => p.name)
			.join(', ');

	const columns: Column<L>[] = [
		{ label: m.contacts_log_date(), cell: dateCell, end: true },
		{ label: m.contacts_log_channel(), cell: channelCell },
		{ label: m.contacts_log_subject(), cell: subjectCell, primary: true },
		{ label: m.contacts_log_by(), cell: byCell, has: (l) => !!l.by_name },
		{ label: m.contacts_log_parties(), cell: othersCell, from: 'xl', has: (l) => !!others(l) }
	];
</script>

{#snippet subjectCell(l: L)}
	<div class="flex min-w-0 flex-col gap-0.5">
		<span class="font-medium">{l.subject}</span>
		{#if l.outcome}
			<span class="line-clamp-2 text-sm whitespace-pre-line text-muted-foreground">{l.outcome}</span
			>
		{/if}
	</div>
{/snippet}
{#snippet dateCell(l: L)}<span class="tabular-nums">{date(l.contacted_on)}</span>{/snippet}
{#snippet channelCell(l: L)}<Badge variant="secondary">{l.channel_label}</Badge>{/snippet}
{#snippet byCell(l: L)}{l.by_name ?? '—'}{/snippet}
{#snippet othersCell(l: L)}{others(l) || '—'}{/snippet}
{#snippet menu(l: L)}
	<RowMenu
		name={l.subject}
		actions={[{ label: m.edit(), onselect: () => edit(l) }]}
		remove={{ run: () => api(`/contact-logs/${l.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<PageSection bare title={m.contacts_log_title()} count={logs.length || undefined}>
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => edit(null)}>
			<PlusIcon data-icon="inline-start" />
			{m.contacts_log_add()}
		</Button>
	{/snippet}
	<DataTable
		rows={logs}
		key={(l) => l.id}
		name={(l) => l.subject}
		label={m.contacts_log_title()}
		{columns}
		{menu}
		empty={{ title: m.contacts_log_empty() }}
	/>
</PageSection>

<ContactLogDialog bind:open log={editing} parties={[party]} />
