<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { treatmentLabel } from '#lib/revenue.js';
	import { slug } from '#lib/slug.js';
	import PlansCard from './plans-card.svelte';
	import RulesCard from './rules-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const nature = (code: string) => data.natures.find((n) => n.code === code);
	let open = $state(false);
	let editing = $state(false);
	let form = $state<Schemas['RevenueCategory']>({
		code: '',
		name: '',
		revenue_nature_code: '',
		active: true
	});

	function edit(c?: Schemas['RevenueCategory']) {
		editing = !!c;
		form = c
			? { ...c }
			: { code: '', name: '', revenue_nature_code: data.natures[0]?.code ?? '', active: true };
		open = true;
	}

	const save = () =>
		api('/revenue-categories', {
			method: 'PUT',
			body: { ...form, code: form.code || slug(form.name) } satisfies Schemas['RevenueCategory']
		});
</script>

<svelte:head><title>{m.revenue_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.revenue_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.revenue_description()}</p>
	</div>
	<Button onclick={() => edit()}>
		<PlusIcon data-icon="inline-start" />
		{m.revenue_new()}
	</Button>
</header>

<div class="grid max-w-5xl gap-4 lg:grid-cols-2">
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.revenue_categories()}</h2></Card.Title>
			{#if data.categories.length === 0}
				<Card.Description>{m.revenue_empty()}</Card.Description>
			{/if}
		</Card.Header>
		{#if data.categories.length > 0}
			<Card.Content>
				<ul class="flex flex-col divide-y rounded-md border">
					{#each data.categories as c (c.code)}
						<li class={['flex items-center gap-3 px-3 py-2', !c.active && 'opacity-60']}>
							<div class="flex min-w-0 flex-1 flex-col gap-1">
								<span class="font-medium">{c.name}</span>
								<span class="text-xs text-muted-foreground">
									{nature(c.revenue_nature_code)?.name ?? c.revenue_nature_code}
								</span>
							</div>
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.revenue_edit({ name: c.name })}
								onclick={() => edit(c)}
							>
								<PencilIcon />
							</Button>
						</li>
					{/each}
				</ul>
			</Card.Content>
		{/if}
	</Card.Root>

	<PlansCard plans={data.plans} />
	<RulesCard rules={data.rules} catalog={data.catalog} />

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.revenue_natures()}</h2></Card.Title>
			<Card.Description>{m.revenue_natures_description()}</Card.Description>
		</Card.Header>
		<Card.Content>
			<ul class="flex flex-col gap-2 text-sm">
				{#each data.natures as n (n.code)}
					<li class="flex items-center justify-between gap-3">
						<span>{n.name}</span>
						<Badge variant="outline">{treatmentLabel[n.treatment]?.() ?? n.treatment}</Badge>
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
</div>

<FormDialog bind:open title={editing ? form.name : m.revenue_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="revenue-name">{m.org_name()}</Field.FieldLabel>
			<Input id="revenue-name" required bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="revenue-nature">{m.revenue_nature()}</Field.FieldLabel>
			<Choice
				id="revenue-nature"
				items={data.natures.map((n) => ({ value: n.code, label: n.name }))}
				bind:value={form.revenue_nature_code}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="revenue-active">{m.checks_active()}</Field.FieldLabel>
			<Switch id="revenue-active" bind:checked={form.active} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
