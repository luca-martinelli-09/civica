<script lang="ts">
	import { resolve } from '$app/paths';
	import CalendarIcon from '@lucide/svelte/icons/calendar-plus';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const date = (iso: string) =>
		new Date(iso).toLocaleDateString(getLocale(), {
			day: 'numeric',
			month: 'long',
			year: 'numeric'
		});
</script>

<svelte:head>
	<title>{m.public_offers_title()} · {data.site.name}</title>
	<meta name="description" content={m.public_offers_description({ name: data.site.name })} />
</svelte:head>

<div class="min-h-dvh bg-background">
	<header class="border-b bg-card">
		<div class="mx-auto flex max-w-2xl items-center justify-between gap-2 px-4 py-3">
			<span class="truncate font-[650]">{data.site.name}</span>
			<Button variant="ghost" size="sm" href={resolve('/portale')}
				>{m.public_offers_portal()}</Button
			>
		</div>
	</header>
	<main class="mx-auto flex max-w-2xl flex-col gap-4 px-4 py-6">
		<header class="flex flex-col gap-1">
			<h1 class="text-2xl font-[650] tracking-[-0.02em]">{m.public_offers_title()}</h1>
			<p class="text-muted-foreground">{m.public_offers_description({ name: data.site.name })}</p>
		</header>
		{#if data.offers.length === 0}
			<p class="text-muted-foreground">{m.portal_no_offers()}</p>
		{:else}
			<ul class="flex flex-col gap-4">
				{#each data.offers as o (o.id)}
					<li>
						<Card.Root>
							<Card.Header>
								<Card.Title><h2>{o.name}</h2></Card.Title>
								{#if o.starts_on}
									<Card.Description>
										{o.ends_on && o.ends_on !== o.starts_on
											? m.public_offers_dates({ from: date(o.starts_on), to: date(o.ends_on) })
											: date(o.starts_on)}
									</Card.Description>
								{/if}
							</Card.Header>
							{#if o.description}
								<Card.Content><p class="text-sm">{o.description}</p></Card.Content>
							{/if}
							<Card.Footer class="flex items-center justify-between gap-2">
								<span class="text-sm text-muted-foreground">
									{o.base_cents ? m.public_offers_from({ amount: money(o.base_cents) }) : ''}
								</span>
								<Button href={resolve('/portale/iscrizione')}>{m.public_offers_enroll()}</Button>
							</Card.Footer>
						</Card.Root>
					</li>
				{/each}
			</ul>
			<Button variant="outline" class="self-start" href="/api/public/offers.ics">
				<CalendarIcon data-icon="inline-start" />
				{m.public_offers_calendar()}
			</Button>
		{/if}
	</main>
</div>
