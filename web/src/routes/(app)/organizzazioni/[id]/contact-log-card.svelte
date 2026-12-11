<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ContactLogDialog from '#lib/components/contacts/contact-log-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { longDate } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	let {
		organization,
		logs
	}: { organization: Schemas['Organization']; logs: Schemas['ContactLog'][] } = $props();

	let open = $state(false);
	let editing = $state<Schemas['ContactLog'] | null>(null);

	function edit(log: Schemas['ContactLog'] | null) {
		editing = log;
		open = true;
	}
</script>

<!-- feed cronologico: resta un elenco, con le azioni nel menu ⋯ -->
<PageSection title={m.contacts_log_title()}>
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => edit(null)}>
			<PlusIcon data-icon="inline-start" />
			{m.contacts_log_add()}
		</Button>
	{/snippet}
	{#if logs.length === 0}
		<EmptyState title={m.contacts_log_empty()} />
	{:else}
		<ol class="flex flex-col gap-3">
			{#each logs as l (l.id)}
				<li class="flex gap-3 rounded-md border bg-card p-3">
					<div class="flex min-w-0 flex-1 flex-col gap-1">
						<div class="flex flex-wrap items-center gap-2">
							<Badge variant="secondary">{l.channel_label}</Badge>
							<span class="font-medium">{l.subject}</span>
						</div>
						{#if l.outcome}<p class="text-sm whitespace-pre-line">{l.outcome}</p>{/if}
						<div class="text-xs text-muted-foreground">
							{[longDate(l.contacted_on), l.by_name, l.parties.map((p) => p.name).join(', ')]
								.filter(Boolean)
								.join(' · ')}
						</div>
					</div>
					<RowMenu
						name={l.subject}
						actions={[{ label: m.edit(), onselect: () => edit(l) }]}
						remove={{ run: () => api(`/contact-logs/${l.id}`, { method: 'DELETE' }) }}
					/>
				</li>
			{/each}
		</ol>
	{/if}
</PageSection>

<ContactLogDialog
	bind:open
	log={editing}
	parties={[{ kind: 'organization', id: organization.id ?? '', name: organization.name }]}
/>
