<script lang="ts">
	import { resolve } from '$app/paths';
	import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
	import PhotoField from '#lib/components/app/photo-field.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import ContactPointsCard from '#lib/components/contacts/contact-points-card.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import ContactLogCard from './contact-log-card.svelte';
	import RelationsCard from './relations-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const o = $derived(data.organization);

	const identity = $derived(
		[
			[m.people_tax_code(), o.tax_code],
			[m.org_vat_number(), o.vat_number],
			[m.orgs_sdi(), o.sdi_code],
			[m.person_section_address(), o.address]
		].filter(([, value]) => value)
	);
</script>

<svelte:head>
	<title>{o.name} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-col gap-1">
	<Button variant="link" class="self-start px-0" href={resolve('/(app)/organizzazioni')}>
		<ArrowLeftIcon data-icon="inline-start" />
		{m.nav_organizations()}
	</Button>
	<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{o.name}</h1>
	{#if o.kind}<div class="text-muted-foreground">{o.kind}</div>{/if}
</header>

<PhotoField subject={o} path="/organizations/{o.id}/photo" />

<div class="grid max-w-4xl gap-4 md:grid-cols-2">
	{#if identity.length > 0}
		<Card.Root class="md:col-span-2">
			<Card.Header><Card.Title><h2>{m.person_section_identity()}</h2></Card.Title></Card.Header>
			<Card.Content>
				<dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
					{#each identity as [label, value] (label)}
						<dt class="text-muted-foreground">{label}</dt>
						<dd>{value}</dd>
					{/each}
				</dl>
			</Card.Content>
		</Card.Root>
	{/if}
	<div class="md:col-span-2">
		<ContactPointsCard owner={{ organization_id: o.id ?? '' }} points={data.points} />
	</div>
	<div class="md:col-span-2">
		<RelationsCard organization={o} relations={data.relations} />
	</div>
	<div class="md:col-span-2">
		<ContactLogCard organization={o} logs={data.logs} />
	</div>
	{#if data.practices.length > 0}
		<Card.Root class="md:col-span-2">
			<Card.Header><Card.Title><h2>{m.orgs_practices()}</h2></Card.Title></Card.Header>
			<Card.Content>
				<ul class="flex flex-col divide-y rounded-md border">
					{#each data.practices as p (p.id)}
						<li class="flex flex-wrap items-center gap-2 px-3 py-2">
							<span class="flex-1 font-medium">{p.title}</span>
							<Badge variant="secondary">{p.type_name}</Badge>
							<Badge variant="outline">{p.state}</Badge>
						</li>
					{/each}
				</ul>
			</Card.Content>
		</Card.Root>
	{/if}
	{#if data.tasks.length > 0}
		<Card.Root class="md:col-span-2">
			<Card.Header><Card.Title><h2>{m.orgs_tasks()}</h2></Card.Title></Card.Header>
			<Card.Content>
				<ul class="flex flex-col divide-y rounded-md border">
					{#each data.tasks as t (t.id)}
						<li
							class="flex flex-wrap items-center gap-2 px-3 py-2"
							class:opacity-60={t.category === 'closed'}
						>
							<span class="flex-1 font-medium">{t.title}</span>
							{#if t.project_name}<span class="text-xs text-muted-foreground">{t.project_name}</span
								>{/if}
							<Badge variant={t.overdue ? 'destructive' : 'outline'}>{t.status_name}</Badge>
						</li>
					{/each}
				</ul>
			</Card.Content>
		</Card.Root>
	{/if}
</div>
