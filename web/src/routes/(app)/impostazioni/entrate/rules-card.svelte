<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { fieldLabel, type Effect } from './price-rules.js';

	/** Regole di prezzo: sconti e maggiorazioni sulle voci scontabili, con condizione ed effetto. */
	let { rules, catalog }: { rules: Schemas['PriceRule'][]; catalog: Schemas['CatalogField'][] } =
		$props();

	function describe(e: Effect) {
		const one = (x: { percent?: number; amount?: number }) =>
			x.percent != null ? `${x.percent}%` : money(x.amount ?? 0);
		const base = e.formula
			? `ƒ ${e.formula}`
			: e.tiers
				? `${fieldLabel(catalog, e.tiers.by)}: ${e.tiers.steps.map((s) => `${s.from} → ${one(s)}`).join(', ')}`
				: one(e);
		return e.max ? `${base} (max ${money(e.max)})` : base;
	}

	const edit = (code: string) => resolve('/(app)/impostazioni/entrate/regole/[code]', { code });

	let error = $state<string | null>(null);
	async function remove(code: string) {
		error = null;
		try {
			await api(`/price-rules/${code}`, { method: 'DELETE' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	let ask = $state<Confirmation | null>(null);
</script>

<Card.Root class="lg:col-span-2">
	<Card.Header>
		<Card.Title><h2>{m.prule_title()}</h2></Card.Title>
		<Card.Description>{rules.length ? m.prule_description() : m.prule_empty()}</Card.Description>
	</Card.Header>
	{#if rules.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each rules as r (r.code)}
					<li class={['flex items-center gap-3 px-3 py-2', !r.active && 'opacity-60']}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{r.name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								<span>{describe(r.effect as Effect)}</span>
								{#if !r.combinable}<Badge variant="outline">{m.prule_not_combinable()}</Badge>{/if}
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.prule_edit({ name: r.name })}
							href={edit(r.code)}
						>
							<PencilIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.prule_delete({ name: r.name })}
							onclick={() =>
								(ask = { title: m.prule_delete({ name: r.name }), run: () => remove(r.code) })}
						>
							<Trash2Icon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" href={edit('nuovo')}>
			<PlusIcon data-icon="inline-start" />
			{m.prule_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<ConfirmDialog bind:confirmation={ask} />
