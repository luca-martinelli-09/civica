<script lang="ts">
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import UsersIcon from '@lucide/svelte/icons/users';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { severityLabel, severityVariant } from '#lib/severity.js';
	import { operations } from './checks.js';

	let { checks }: { checks: Schemas['Check'][] } = $props();

	const edit = (id: string) => resolve('/(app)/impostazioni/regole/controlli/[id]', { id });

	let error = $state<string | null>(null);
	let flagged = $state<{ name: string; people: Schemas['FlaggedPerson'][] } | null>(null);

	async function people(c: Schemas['Check']) {
		error = null;
		try {
			const list = await api<Schemas['FlaggedPerson'][]>(`/consistency-checks/${c.id}/people`);
			flagged = { name: c.name, people: list };
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.checks_title()}</h2></Card.Title>
		<Card.Description>
			{checks.length === 0 ? m.checks_empty() : m.checks_description()}
		</Card.Description>
	</Card.Header>
	{#if checks.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each checks as c (c.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!c.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{c.name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								<Badge variant={severityVariant(c.severity)}>{severityLabel(c.severity)}</Badge>
								{#if !c.active}<Badge variant="outline">{m.checks_inactive()}</Badge>{/if}
								<span>
									{c.enforce_on.length
										? c.enforce_on.map((o) => operations[o]?.() ?? o).join(', ')
										: m.checks_enforce_none()}
								</span>
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.checks_people({ name: c.name })}
							onclick={() => people(c)}
						>
							<UsersIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.checks_edit({ name: c.name })}
							href={edit(c.id)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" href={edit('nuovo')}>
			<PlusIcon data-icon="inline-start" />
			{m.checks_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<Dialog.Root open={flagged !== null} onOpenChange={(o) => !o && (flagged = null)}>
	<Dialog.Content>
		<Dialog.Header>
			<Dialog.Title>{flagged ? m.checks_people({ name: flagged.name }) : ''}</Dialog.Title>
		</Dialog.Header>
		{#if flagged?.people.length}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each flagged.people as p (p.id)}
					<li>
						<a
							class="block px-3 py-2 text-sm hover:bg-muted"
							href={resolve('/(app)/persone/[id]', { id: p.id })}
						>
							{p.last_name}
							{p.first_name}
						</a>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="text-sm text-muted-foreground">{m.checks_people_empty()}</p>
		{/if}
	</Dialog.Content>
</Dialog.Root>
