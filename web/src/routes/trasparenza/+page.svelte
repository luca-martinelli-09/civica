<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
	import { date as day } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Contributi pubblici incassati nell'anno e responsabile della tutela dei minori. */
	let { data }: PageProps = $props();
	// gli anni dal primo con qualcosa da pubblicare; un anno scelto a mano resta nell'elenco
	const years = $derived(
		data.page.years.includes(data.page.year)
			? data.page.years
			: [data.page.year, ...data.page.years].sort((a, b) => b - a)
	);
	function pick(year: string) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${resolve('/trasparenza')}?anno=${year}`);
	}
</script>

<svelte:head>
	<title>{m.transparency_title()} · {data.site.name}</title>
	<meta name="description" content={m.transparency_description({ name: data.site.name })} />
</svelte:head>

<div class="min-h-dvh bg-background">
	<header class="border-b bg-card">
		<div class="mx-auto flex max-w-3xl items-center gap-3 px-4 py-3">
			{#if data.site.theme?.icon}
				<img
					src="/api/site/icon?v={data.site.theme.icon}"
					alt=""
					class="size-8 shrink-0 rounded-lg"
				/>
			{/if}
			<span class="truncate font-[650]">{data.site.name}</span>
		</div>
	</header>
	<main class="mx-auto flex max-w-3xl flex-col gap-6 px-4 py-6">
		<header class="flex flex-wrap items-end justify-between gap-3">
			<div class="flex flex-col gap-1">
				<h1 class="type-page">{m.transparency_title()}</h1>
				<p class="text-muted-foreground">{m.transparency_description({ name: data.site.name })}</p>
			</div>
			<Field.Field class="w-32">
				<Field.FieldLabel for="tr-year">{m.transparency_year()}</Field.FieldLabel>
				<Choice
					id="tr-year"
					items={years.map((y) => ({ value: String(y), label: String(y) }))}
					value={String(data.page.year)}
					onchange={(v) => pick(v)}
				/>
			</Field.Field>
		</header>

		{#each data.page.entities as e (e.name)}
			<section class="flex flex-col gap-4">
				{#if data.page.entities.length > 1 || e.name !== data.site.name}
					<h2 class="type-section">
						{e.name}
						{#if e.tax_code}<span class="font-normal text-muted-foreground">
								· {m.transparency_tax_code({ code: e.tax_code })}</span
							>{/if}
					</h2>
				{/if}
				<Card.Root>
					<Card.Header>
						<Card.Title><h3>{m.transparency_grants({ year: data.page.year })}</h3></Card.Title>
						<Card.Description>{m.transparency_grants_hint()}</Card.Description>
					</Card.Header>
					<Card.Content>
						{#if e.grants.length === 0}
							<p class="text-sm text-muted-foreground">{m.transparency_no_grants()}</p>
						{:else}
							<Table.Root>
								<Table.Header>
									<Table.Row>
										<Table.Head>{m.transparency_grantor()}</Table.Head>
										<Table.Head>{m.transparency_purpose()}</Table.Head>
										<Table.Head>{m.transparency_received_on()}</Table.Head>
										<Table.Head class="text-right">{m.transparency_amount()}</Table.Head>
									</Table.Row>
								</Table.Header>
								<Table.Body>
									{#each e.grants as g, i (i)}
										<Table.Row>
											<Table.Cell class="font-medium">{g.grantor}</Table.Cell>
											<Table.Cell class="whitespace-normal">{g.title}</Table.Cell>
											<Table.Cell>{day(g.received_on)}</Table.Cell>
											<Table.Cell class="text-right tabular-nums"
												>{money(g.received_cents)}</Table.Cell
											>
										</Table.Row>
									{/each}
								</Table.Body>
							</Table.Root>
						{/if}
					</Card.Content>
				</Card.Root>
				{#if e.safeguarding_officer}
					<Card.Root>
						<Card.Header>
							<Card.Title><h3>{m.transparency_officer()}</h3></Card.Title>
							<Card.Description>{m.transparency_officer_hint()}</Card.Description>
						</Card.Header>
						<Card.Content class="text-sm">
							<p class="font-medium">{e.safeguarding_officer.name}</p>
							{#if e.safeguarding_officer.contact_email}
								<p class="text-muted-foreground">{e.safeguarding_officer.contact_email}</p>
							{/if}
						</Card.Content>
					</Card.Root>
				{/if}
				{#if e.notices.length > 0}
					<Card.Root>
						<Card.Header>
							<Card.Title><h3>{m.transparency_notices()}</h3></Card.Title>
							<Card.Description>{m.transparency_notices_hint()}</Card.Description>
						</Card.Header>
						<Card.Content>
							<ul class="flex flex-col gap-1 text-sm">
								{#each e.notices as n (n.slug)}
									<li>
										<a
											class="font-medium underline-offset-4 hover:underline"
											href={resolve('/informative/[slug]', { slug: n.slug })}>{n.title}</a
										>
									</li>
								{/each}
							</ul>
						</Card.Content>
					</Card.Root>
				{/if}
				{#each e.bodies as b, n (n)}
					<Card.Root>
						<Card.Header>
							<Card.Title><h3>{b.name}</h3></Card.Title>
							<Card.Description
								>{m.transparency_bodies_hint({ year: data.page.year })}</Card.Description
							>
						</Card.Header>
						<Card.Content>
							<Table.Root>
								<Table.Header>
									<Table.Row>
										<Table.Head>{m.transparency_office_person()}</Table.Head>
										<Table.Head>{m.transparency_office_role()}</Table.Head>
										<Table.Head class="text-right"
											>{m.transparency_office_compensation()}</Table.Head
										>
									</Table.Row>
								</Table.Header>
								<Table.Body>
									{#each b.offices as o, i (i)}
										<Table.Row>
											<Table.Cell>{o.name}</Table.Cell>
											<Table.Cell>
												{o.role}
												{#if o.ended_on}
													<span class="text-muted-foreground"
														>· {m.transparency_office_until({
															date: day(o.ended_on)
														})}</span
													>
												{/if}
											</Table.Cell>
											<Table.Cell class="text-right tabular-nums">
												{o.compensation_cents == null
													? '—'
													: o.compensation_cents === 0
														? m.transparency_office_free()
														: money(o.compensation_cents)}
											</Table.Cell>
										</Table.Row>
									{/each}
								</Table.Body>
							</Table.Root>
						</Card.Content>
					</Card.Root>
				{/each}
			</section>
		{/each}
	</main>
</div>
