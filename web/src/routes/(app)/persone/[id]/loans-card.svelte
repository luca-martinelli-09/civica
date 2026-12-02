<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import { alertLabel } from '#lib/components/inventory/loan-labels.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Cosa ha avuto la persona e cosa ha ancora: beni, divise, kit. */
	let { person }: { person: string } = $props();

	let loans = $state<Schemas['Loan'][]>([]);
	$effect(() => {
		api<Schemas['Loan'][]>(`/asset-loans?person_id=${person}`)
			.then((l) => (loans = l))
			.catch(() => (loans = []));
	});
	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
</script>

{#if loans.length}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.loan_person_title()}</h2></Card.Title>
		</Card.Header>
		<Card.Content>
			<ul class="flex flex-col divide-y text-sm">
				{#each loans as l (l.id)}
					<li class="flex flex-wrap items-center gap-2 py-2 first:pt-0 last:pb-0">
						<span class="flex flex-1 flex-col">
							{#if l.asset_id}
								<a
									class="font-medium underline-offset-2 hover:underline"
									href={resolve('/(app)/inventario/[id]', { id: l.asset_id })}
									>{l.item}{l.code ? ` · ${l.code}` : ''}</a
								>
							{:else}
								<span class="font-medium">{l.quantity} × {l.item}</span>
							{/if}
							<span class="text-muted-foreground">
								{l.kind_label} · {day(l.starts_on)} –
								{l.returned_on ? day(l.returned_on) : m.inventory_still_out()}
							</span>
						</span>
						{#each l.alerts as a (a)}
							<Badge variant="destructive">{alertLabel[a]?.()}</Badge>
						{/each}
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
{/if}
