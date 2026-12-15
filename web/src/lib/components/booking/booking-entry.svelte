<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import { time } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** L'ingresso di una prenotazione: il QR del codice, o un QR a persona, e se è già entrata. */
	let { b }: { b: Schemas['ManagedBooking'] } = $props();
</script>

{#if b.passes.length}
	<p class="text-sm text-muted-foreground">{m.manage_booking_passes_hint()}</p>
	<!-- quante colonne ci stanno: due nella pagina pubblica, una nella colonna stretta del portale -->
	<ul class="grid grid-cols-[repeat(auto-fill,minmax(11rem,1fr))] gap-3">
		{#each b.passes as p (p.code)}
			<li class="flex flex-col items-center gap-1 rounded-md border p-3">
				<span class="font-medium">{p.holder}</span>
				{#if p.entered}
					<span class="text-xs text-muted-foreground">{m.manage_booking_pass_entered()}</span>
				{:else}
					<div class="w-40 rounded-md bg-white p-2 [&_svg]:h-auto [&_svg]:w-full">
						<!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG del QR generato dal server, senza testo dell'utente -->
						{@html p.qr_svg}
					</div>
				{/if}
				<span class="font-mono text-xs">{p.code}</span>
			</li>
		{/each}
	</ul>
{:else if b.qr_svg && !b.checked_in_at}
	<div class="flex flex-col items-center gap-1 self-center">
		<div class="w-48 rounded-md bg-white p-2 [&_svg]:h-auto [&_svg]:w-full">
			<!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG del QR generato dal server, senza testo dell'utente -->
			{@html b.qr_svg}
		</div>
		<span class="text-xs text-muted-foreground">{m.manage_booking_qr_hint()}</span>
	</div>
{/if}
{#if b.checked_in_at}
	<p class="text-sm">{m.manage_booking_checked_in({ time: time(b.checked_in_at) })}</p>
{/if}
