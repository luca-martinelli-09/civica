<script lang="ts">
	import PlusIcon from '@lucide/svelte/icons/plus';
	import QrCodeIcon from '@lucide/svelte/icons/qr-code';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { alertLabel } from '#lib/components/inventory/loan-labels.js';
	import AssetDialog from './asset-dialog.svelte';
	import CategoriesDialog from './categories-dialog.svelte';
	import StockCard from './stock-card.svelte';
	import RequestsCard from './requests-card.svelte';
	import type { PageProps } from './$types';

	/** I beni dell'ente: dove sono, in che stato, chi li ha. */
	let { data }: PageProps = $props();

	let assetOpen = $state(false);
	let categoryOpen = $state(false);
	let q = $derived(data.query.q ?? '');
	const locations = $derived(
		[...new Set(data.assets.map((a) => a.location).filter(Boolean))].sort() as string[]
	);
	// revisione entro 30 giorni o già passata
	const today = new Date().toLocaleDateString('sv');
	const soon = new Date(Date.now() + 30 * 86_400_000).toLocaleDateString('sv');
	const statusLabel = (code: string) =>
		data.options.statuses.find((s) => s.code === code)?.label ?? code;

	function filter(patch: Record<string, string>) {
		const params = new URLSearchParams(
			Object.entries({ ...data.query, ...patch }).filter(([, v]) => v)
		);
		const url = resolve('/(app)/inventario');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?${params}`);
	}
</script>

<svelte:head><title>{m.inventory_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.inventory_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.inventory_description()}</p>
	</div>
	<div class="flex flex-wrap gap-2">
		<Button variant="ghost" href={resolve('/(app)/inventario/giri')}>{m.stocktake_title()}</Button>
		<Button variant="ghost" onclick={() => (categoryOpen = true)}>
			{m.inventory_new_category()}
		</Button>
		<Button
			variant="outline"
			href={`${resolve('/(app)/inventario/etichette')}?${new URLSearchParams(data.query.location ? { location: data.query.location } : {})}`}
		>
			<QrCodeIcon data-icon="inline-start" />
			{m.inventory_labels()}
		</Button>
		<Button
			disabled={!data.categories.some((c) => c.mode === 'item')}
			onclick={() => (assetOpen = true)}
		>
			<PlusIcon data-icon="inline-start" />
			{m.inventory_new()}
		</Button>
	</div>
</header>

<div class="flex max-w-6xl flex-col gap-4">
	<RequestsCard requests={data.requests} />
	{#if data.alerts.length}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.loan_alerts()}</h2></Card.Title>
				<Card.Description>{m.loan_alerts_hint()}</Card.Description>
			</Card.Header>
			<Card.Content>
				<ul class="flex flex-col divide-y text-sm">
					{#each data.alerts as l (l.id)}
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
								{#if l.person_id}
									<a
										class="text-muted-foreground underline-offset-2 hover:underline"
										href={resolve('/(app)/persone/[id]', { id: l.person_id })}>{l.holder_name}</a
									>
								{:else}
									<span class="text-muted-foreground">{l.holder_name}</span>
								{/if}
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

	<Card.Root>
		<Card.Header>
			<form
				class="grid gap-3 sm:grid-cols-4"
				onsubmit={(e) => {
					e.preventDefault();
					filter({ q });
				}}
			>
				<Field.Field>
					<Field.FieldLabel for="inv-q">{m.inventory_search()}</Field.FieldLabel>
					<Input id="inv-q" type="search" bind:value={q} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="inv-location">{m.inventory_location()}</Field.FieldLabel>
					<Choice
						id="inv-location"
						items={[
							{ value: '', label: m.inventory_all() },
							...locations.map((l) => ({ value: l, label: l }))
						]}
						value={data.query.location ?? ''}
						onchange={(v) => filter({ location: v })}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="inv-category">{m.inventory_category()}</Field.FieldLabel>
					<Choice
						id="inv-category"
						items={[
							{ value: '', label: m.inventory_all() },
							...data.categories
								.filter((c) => c.mode === 'item')
								.map((c) => ({ value: c.code, label: c.name }))
						]}
						value={data.query.category ?? ''}
						onchange={(v) => filter({ category: v })}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="inv-status">{m.inventory_status()}</Field.FieldLabel>
					<Choice
						id="inv-status"
						items={[
							{ value: '', label: m.inventory_all() },
							...data.options.statuses.map((s) => ({ value: s.code, label: s.label }))
						]}
						value={data.query.status ?? ''}
						onchange={(v) => filter({ status: v })}
					/>
				</Field.Field>
				<label class="flex min-h-9 items-center gap-2 self-end text-sm">
					<Checkbox
						checked={data.query.due === 'true'}
						onCheckedChange={(on) => filter({ due: on ? 'true' : '' })}
					/>
					{m.inventory_due_filter()}
				</label>
			</form>
		</Card.Header>
		<Card.Content>
			{#if data.assets.length === 0}
				<p class="text-sm text-muted-foreground">{m.inventory_none()}</p>
			{:else}
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>{m.inventory_code()}</Table.Head>
							<Table.Head>{m.inventory_name()}</Table.Head>
							<Table.Head>{m.inventory_location()}</Table.Head>
							<Table.Head>{m.inventory_status()}</Table.Head>
							<Table.Head>{m.inventory_holder()}</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each data.assets as a (a.id)}
							<Table.Row>
								<Table.Cell class="font-mono">
									<a
										class="underline-offset-2 hover:underline"
										href={resolve('/(app)/inventario/[id]', { id: a.id })}>{a.code}</a
									>
								</Table.Cell>
								<Table.Cell>
									<span class="flex flex-col">
										<span>{a.name}</span>
										<span class="text-xs text-muted-foreground">{a.category_name}</span>
									</span>
								</Table.Cell>
								<Table.Cell>{a.location ?? '—'}</Table.Cell>
								<Table.Cell>
									<span class="flex flex-wrap gap-1">
										<Badge variant="secondary">{statusLabel(a.status)}</Badge>
										{#if a.next_due && a.next_due <= soon}
											<Badge variant={a.next_due < today ? 'destructive' : 'outline'}>
												{m.inventory_due_badge({
													date: new Date(a.next_due).toLocaleDateString(getLocale())
												})}
											</Badge>
										{/if}
									</span>
								</Table.Cell>
								<Table.Cell>
									{#if a.holder_person_id}
										<a
											class="underline-offset-2 hover:underline"
											href={resolve('/(app)/persone/[id]', { id: a.holder_person_id })}
											>{a.holder_name}</a
										>
									{:else}
										{a.holder_name ?? '—'}
									{/if}
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			{/if}
		</Card.Content>
	</Card.Root>

	<StockCard
		stocks={data.stocks}
		categories={data.categories}
		lists={data.lists}
		structure={data.structure}
		options={data.options}
	/>
</div>

<AssetDialog
	bind:open={assetOpen}
	categories={data.categories}
	fieldGroups={data.fieldGroups}
	lists={data.lists}
	options={data.options}
	structure={data.structure}
/>
<CategoriesDialog bind:open={categoryOpen} lists={data.lists} />
