<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import RulesCard from './rules-card.svelte';
	import TypesCard from './types-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	function pick(entity: string) {
		const url = resolve('/(app)/impostazioni/tesseramento');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?entita=${entity}`, { reset: false });
	}
</script>

<svelte:head><title>{m.ms_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.ms_title()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.ms_description()}</p>
</header>

<div class="flex max-w-4xl flex-col gap-4">
	{#if data.entities.length > 1}
		<Field.Field class="sm:w-80">
			<Field.FieldLabel for="ms-entity">{m.ms_entity()}</Field.FieldLabel>
			<Choice
				id="ms-entity"
				items={data.entities.map((e) => ({ value: e.id, label: e.name }))}
				value={data.entity}
				onchange={(v) => pick(v)}
			/>
		</Field.Field>
	{/if}
	<TypesCard entity={data.entity} types={data.types} />
	<RulesCard entity={data.entity} types={data.types} rules={data.rules} />
</div>
