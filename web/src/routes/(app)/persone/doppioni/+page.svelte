<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const reason: Record<string, () => string> = {
		email: m.dup_reason_email,
		phone: m.dup_reason_phone,
		name_birth: m.dup_reason_name_birth,
		name: m.dup_reason_name
	};
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const details = (p: Schemas['PersonRow']) =>
		[p.birth_date && date(p.birth_date), p.tax_code, p.email, p.phone, p.city]
			.filter(Boolean)
			.join(' · ') || '—';

	async function different(pair: Schemas['DuplicatePair']) {
		await api('/persons/not-duplicates', {
			method: 'POST',
			body: { person_id: pair.a.id, other_person_id: pair.b.id } satisfies Schemas['PersonPair']
		});
		await invalidateAll();
	}
</script>

<svelte:head>
	<title>{m.dup_title()} · {m.app_name()}</title>
</svelte:head>

<PageHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=persone` }]}
	title={m.dup_title()}
	description={m.dup_description()}
/>

{#if data.pairs.length === 0}
	<Empty.Root class="rounded-2xl border bg-card">
		<Empty.Header><Empty.Title>{m.dup_empty()}</Empty.Title></Empty.Header>
	</Empty.Root>
{:else}
	<div class="flex flex-col gap-3">
		{#each data.pairs as pair (pair.a.id + pair.b.id)}
			<Card.Root>
				<Card.Content class="flex flex-col gap-3">
					<Badge variant="secondary" class="self-start"
						>{reason[pair.reason]?.() ?? pair.reason}</Badge
					>
					{#each [pair.a, pair.b] as p (p.id)}
						<div class="flex flex-col">
							<a
								class="font-medium underline-offset-4 hover:underline"
								href={resolve('/(app)/persone/[id]', { id: p.id })}>{p.last_name} {p.first_name}</a
							>
							<span class="text-xs text-muted-foreground">{details(p)}</span>
						</div>
					{/each}
				</Card.Content>
				<Card.Footer class="flex flex-wrap gap-2">
					<Button href={`${resolve('/(app)/persone/unisci')}?a=${pair.a.id}&b=${pair.b.id}`}>
						{m.dup_merge()}
					</Button>
					<Button variant="ghost" onclick={() => different(pair)}>{m.dup_different()}</Button>
				</Card.Footer>
			</Card.Root>
		{/each}
	</div>
{/if}
