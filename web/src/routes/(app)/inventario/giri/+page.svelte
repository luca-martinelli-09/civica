<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** I giri di inventario: un armadio alla volta, col telefono. */
	let { data }: PageProps = $props();
	let open = $state(false);
	let location = $state('');
	const start = async () => {
		const { id } = await api<Schemas['Saved']>('/inventory-sessions', {
			method: 'POST',
			body: { location, note: null } satisfies Schemas['SessionInput']
		});
		await goto(resolve('/(app)/inventario/giri/[id]', { id }));
	};
	const when = (iso: string) =>
		new Date(iso).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
</script>

<svelte:head><title>{m.stocktake_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<a
			class="text-sm text-muted-foreground underline-offset-2 hover:underline"
			href={resolve('/(app)/inventario')}>{m.inventory_title()}</a
		>
		<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.stocktake_title()}</h1>
		<p class="max-w-3xl text-sm text-muted-foreground">{m.stocktake_description()}</p>
	</div>
	<Button onclick={() => ((location = data.locations[0] ?? ''), (open = true))}>
		{m.stocktake_start()}
	</Button>
</header>

{#if data.sessions.length === 0}
	<p class="text-muted-foreground">{m.stocktake_none()}</p>
{:else}
	<Card.Root class="max-w-3xl py-0">
		<ul class="flex flex-col divide-y">
			{#each data.sessions as s (s.id)}
				<li>
					<a
						class="flex items-center gap-3 px-4 py-3 hover:bg-muted/50"
						href={resolve('/(app)/inventario/giri/[id]', { id: s.id })}
					>
						<span class="flex flex-1 flex-col">
							<span class="font-medium">{s.location}</span>
							<span class="text-sm text-muted-foreground">
								{when(s.started_at)} · {m.stocktake_checked({ count: s.checked })}
							</span>
						</span>
						<Badge variant={s.closed_at ? 'outline' : 'secondary'}>
							{s.closed_at ? m.stocktake_closed() : m.stocktake_open()}
						</Badge>
					</a>
				</li>
			{/each}
		</ul>
	</Card.Root>
{/if}

<FormDialog bind:open title={m.stocktake_start()} onsubmit={start}>
	<Field.Field>
		<Field.FieldLabel for="st-loc">{m.inventory_location()}</Field.FieldLabel>
		<Input id="st-loc" list="st-locations" required bind:value={location} />
		<datalist id="st-locations">
			{#each data.locations as l (l)}<option value={l}></option>{/each}
		</datalist>
	</Field.Field>
</FormDialog>
