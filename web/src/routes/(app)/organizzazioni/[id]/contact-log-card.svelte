<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { invalidateAll } from '$app/navigation';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import ContactLogDialog from '#lib/components/contacts/contact-log-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let {
		organization,
		logs
	}: { organization: Schemas['Organization']; logs: Schemas['ContactLog'][] } = $props();

	let open = $state(false);
	let editing = $state<Schemas['ContactLog'] | null>(null);
	let error = $state<string | null>(null);

	const day = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), { dateStyle: 'medium' });

	function edit(log: Schemas['ContactLog'] | null) {
		editing = log;
		open = true;
	}

	async function remove(id: string) {
		error = null;
		try {
			await api(`/contact-logs/${id}`, { method: 'DELETE' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	let ask = $state<Confirmation | null>(null);
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.contacts_log_title()}</h2></Card.Title>
		{#if logs.length === 0}<Card.Description>{m.contacts_log_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if logs.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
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
								{[day(l.contacted_on), l.by_name, l.parties.map((p) => p.name).join(', ')]
									.filter(Boolean)
									.join(' · ')}
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.contacts_log_edit()}
							onclick={() => edit(l)}
						>
							<PencilIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.timeline_remove()}
							onclick={() =>
								(ask = { title: m.timeline_remove(), detail: l.subject, run: () => remove(l.id) })}
						>
							<Trash2Icon />
						</Button>
					</li>
				{/each}
			</ol>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={() => edit(null)}>
			<PlusIcon data-icon="inline-start" />
			{m.contacts_log_add()}
		</Button>
	</Card.Footer>
</Card.Root>

<ContactLogDialog
	bind:open
	log={editing}
	parties={[{ kind: 'organization', id: organization.id ?? '', name: organization.name }]}
/>

<ConfirmDialog bind:confirmation={ask} />
