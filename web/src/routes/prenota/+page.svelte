<script lang="ts">
	import { resolve } from '$app/paths';
	import PublicBooking from '#lib/components/booking/public-booking.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Gli spazi che si prenotano senza account: pagina pubblica. */
	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>{m.public_booking_title()} · {data.site.name}</title>
	<meta name="description" content={m.public_booking_description({ name: data.site.name })} />
</svelte:head>

<div class="min-h-dvh bg-background">
	<header class="border-b bg-card">
		<div class="mx-auto flex max-w-2xl items-center justify-between gap-2 px-4 py-3">
			<span class="truncate font-[650]">{data.site.name}</span>
			<Button variant="ghost" size="sm" href={resolve('/portale/prenota')}>
				{m.public_events_login()}
			</Button>
		</div>
	</header>
	<main class="mx-auto flex max-w-2xl flex-col gap-4 px-4 py-6">
		<header class="flex flex-col gap-1">
			<h1 class="text-2xl font-[650] tracking-[-0.02em]">{m.public_booking_title()}</h1>
			<p class="text-muted-foreground">{m.public_booking_description({ name: data.site.name })}</p>
		</header>
		<PublicBooking spaces={data.spaces} />
	</main>
</div>
