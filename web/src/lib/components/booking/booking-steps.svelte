<script lang="ts">
	import ChevronUpIcon from '@lucide/svelte/icons/chevron-up';
	import { tick, untrack, type Snippet } from 'svelte';
	import { pushState, replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import {
		firstBlocked,
		STEP_PARAM,
		stepOfSlug,
		stepShown,
		stepSlug,
		type Step
	} from '#lib/booking-steps.js';
	import { clearFieldErrors, formError, markFields } from '#lib/field-errors.js';
	import { cn } from '#lib/utils.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * La prenotazione a passi: un passo alla volta (nell'URL, `?passo=`, così Indietro del browser
	 * torna al passo prima), «Indietro» e «Continua», e il riepilogo accanto (da 1024 px, fisso
	 * scorrendo) o nella barra in fondo col totale e il pulsante (sul telefono, apribile). Ogni passo
	 * resta nella pagina anche quando non si vede, così le scelte e i caricamenti restano. Prima di
	 * andare avanti `issues` dice cosa manca (per `id` del controllo, o un testo senza controllo):
	 * i testi vanno sotto i campi. Un errore dell'API torna al passo del campo sbagliato o a quello
	 * di `errorStep`.
	 */
	let {
		steps,
		issues,
		errorStep,
		confirm,
		confirmLabel,
		total,
		level = 2,
		barClass,
		stickyClass,
		content,
		summary,
		note
	}: {
		/** Tutti i passi, nell'ordine; quelli `skip` restano nella pagina ma non si mostrano. */
		steps: { key: Step; label: string; skip?: boolean }[];
		/** Cosa manca nel passo: `id` del controllo (o una chiave qualunque) → testo. */
		issues: (step: Step) => Record<string, string>;
		/** Il passo a cui riportare un errore dell'API senza campo (es. l'orario occupato). */
		errorStep?: (e: unknown) => Step | undefined;
		/** Prenota; un errore lanciato si mostra nel passo giusto. */
		confirm: () => Promise<void>;
		confirmLabel: string;
		/** Il totale per la barra in fondo e il riepilogo. */
		total: string;
		/** Il livello dei titoli dei passi. */
		level?: 2 | 3;
		/** Dove sta la barra flottante del telefono (es. sopra il menu del portale). */
		barClass?: string;
		/** La barra in fondo sul computer: es. i margini negativi per andare da bordo a bordo. */
		stickyClass?: string;
		content: Snippet<[Step]>;
		/** Le righe del riepilogo (spazio, quando, persone…). */
		summary: Snippet;
		/** Sotto il pulsante del riepilogo (es. «Se non paghi in tempo…»). */
		note?: Snippet;
	} = $props();

	const uid = $props.id();
	const active = $derived(steps.filter((s) => !s.skip).map((s) => s.key));
	const blocked = (s: Step) => Object.keys(issues(s)).length > 0;

	// aprendo la pagina su un passo più avanti (un link, una bozza persa) si torna al primo passo
	// che ha ancora qualcosa che manca; l'URL si sistema al primo cambio di passo
	const asked = () => stepOfSlug(page.url.searchParams.get(STEP_PARAM));
	const resume = untrack(() => {
		const at = stepShown(asked(), active);
		const to = firstBlocked(at, active, blocked);
		return to === at ? null : to;
	});
	// pushState non aggiorna page.url (routing superficiale): il passo scelto viaggia in page.state
	const first = untrack(() => resume ?? asked());
	const current = $derived(
		stepShown((page.state.bookingStep as Step | undefined) ?? first, active)
	);
	const index = $derived(active.indexOf(current));
	const last = $derived(current === 'confirm');
	const labelOf = (s: Step) => steps.find((x) => x.key === s)?.label ?? '';

	let form = $state<HTMLFormElement>();
	const headings: Partial<Record<Step, HTMLElement>> = {};
	// i testi senza un campo, nel passo dove si mostrano
	let notes = $state<{ step: Step; text: string } | null>(null);
	let busy = $state(false);
	let open = $state(false);
	let focusAfter: HTMLElement | null = null;

	const urlFor = (s: Step) => {
		const url = new URL(page.url.href);
		url.searchParams.set(STEP_PARAM, stepSlug(s));
		return url;
	};
	function go(s: Step, focus: HTMLElement | null = null) {
		focusAfter = focus;
		open = false;
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- la pagina stessa, cambia solo il passo
		pushState(urlFor(s), { bookingFrom: current, bookingStep: s });
	}
	function previous() {
		const to = active[index - 1];
		if (!to) return;
		// se si è arrivati da lì si torna indietro nella cronologia, così non si allunga
		if (page.state.bookingFrom === to) history.back();
		else {
			focusAfter = null;
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- la pagina stessa, cambia solo il passo
			replaceState(urlFor(to), { bookingStep: to });
		}
	}

	// cambiando passo (anche con Indietro del browser) il focus va al titolo, o al campo sbagliato
	let seen = untrack(() => current);
	$effect(() => {
		const now = current;
		if (now === seen) return;
		seen = now;
		untrack(() => {
			if (notes && notes.step !== current) notes = null;
			tick().then(() => {
				(focusAfter ?? headings[current])?.focus();
				focusAfter = null;
			});
		});
	});

	function show(step: Step, found: Record<string, string>) {
		if (!form) return;
		clearFieldErrors(form);
		const { marked, unmatched } = markFields(form, Object.entries(found));
		notes = unmatched.length ? { step, text: unmatched.join(' ') } : null;
		if (step !== current) go(step, marked[0] ?? null);
		else marked[0]?.focus();
	}

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		if (busy) return;
		// anche i passi prima: una scelta può essere cambiata (un orario che non c'è più)
		for (const s of active.slice(0, index + 1)) {
			const found = issues(s);
			if (Object.keys(found).length) return show(s, found);
		}
		if (form) clearFieldErrors(form);
		notes = null;
		if (!last) return go(active[index + 1]);
		busy = true;
		try {
			await confirm();
		} catch (err) {
			if (!form) return;
			const text = formError(err, form);
			const marked = form.querySelector<HTMLElement>('[data-field-marked]');
			const step = ((marked?.closest('[data-step]') as HTMLElement | null)?.dataset.step ??
				errorStep?.(err) ??
				current) as Step;
			notes = { step, text };
			if (step !== current) go(step, marked);
			else marked?.focus();
		} finally {
			busy = false;
		}
	}
</script>

{#snippet primary(cls: string)}
	<Button type="submit" class={cls} disabled={busy}>
		{#if busy}<Spinner />{/if}
		{last ? confirmLabel : m.booking_next()}
	</Button>
{/snippet}

<!-- il riepilogo accanto solo se c'è posto (la pagina pubblica sì, il portale stretto no) -->
<div class="@container">
	<form
		bind:this={form}
		novalidate
		class="grid items-start gap-6 pb-24 @4xl:grid-cols-[minmax(0,1fr)_20rem] @4xl:pb-0"
		onsubmit={submit}
	>
		<div class="flex min-w-0 flex-col gap-5">
			{#if active.length > 1}
				<ol class="flex gap-1.5" aria-label={m.booking_steps()}>
					{#each active as s, i (s)}
						<li
							class={cn(
								'h-1 flex-1 rounded-full motion-safe:transition-colors',
								i <= index ? 'bg-primary' : 'bg-border'
							)}
							aria-current={i === index ? 'step' : undefined}
						>
							<span class="sr-only">{labelOf(s)}</span>
						</li>
					{/each}
				</ol>
			{/if}
			{#each steps as s (s.key)}
				<section
					data-step={s.key}
					hidden={s.key !== current}
					aria-labelledby="{uid}-{s.key}"
					class="flex flex-col gap-4 motion-safe:animate-in motion-safe:duration-200 motion-safe:fade-in-0 motion-safe:slide-in-from-bottom-1"
				>
					<div class="flex flex-col gap-0.5">
						{#if active.length > 1 && !s.skip}
							<p class="text-sm text-muted-foreground">
								{m.portal_step_of({ n: active.indexOf(s.key) + 1, total: active.length })}
							</p>
						{/if}
						<svelte:element
							this={`h${level}`}
							bind:this={headings[s.key]}
							id="{uid}-{s.key}"
							tabindex="-1"
							class="type-section outline-none"
						>
							{s.label}
						</svelte:element>
					</div>
					{@render content(s.key)}
				</section>
			{/each}
			{#if notes && notes.step === current}<ErrorAlert message={notes.text} />{/if}
			{#if index > 0}
				<Button variant="outline" class="self-start @4xl:hidden" onclick={previous}>
					{m.portal_previous()}
				</Button>
			{/if}
			{#if last}{@render note?.()}{/if}
		</div>

		<aside class="hidden @4xl:sticky @4xl:top-6 @4xl:block" aria-labelledby="{uid}-summary">
			<div class="flex flex-col gap-4 rounded-xl bg-card p-5 text-sm ring-1 ring-foreground/10">
				<svelte:element this={`h${level}`} id="{uid}-summary" class="font-semibold">
					{m.booking_summary()}
				</svelte:element>
				{@render summary()}
				<p class="flex items-baseline justify-between gap-3 border-t pt-3 font-semibold">
					<span>{m.booking_total()}</span>
					<span class="tabular-nums">{total}</span>
				</p>
			</div>
		</aside>

		<!-- computer: Indietro e Avanti in una barra che resta in fondo mentre si scorre, come i
			pulsanti dei moduli del back-office -->
		<div
			class={cn(
				'sticky bottom-0 z-10 hidden items-center gap-3 border-t bg-background/95 py-3 backdrop-blur @4xl:col-span-2 @4xl:flex',
				stickyClass
			)}
		>
			{#if index > 0}
				<Button variant="outline" onclick={previous}>{m.portal_previous()}</Button>
			{/if}
			{@render primary('ml-auto')}
		</div>

		<!-- telefono: riepilogo e Avanti in una barra flottante, staccata dai bordi -->
		<div
			class={cn(
				'fixed inset-x-3 bottom-[calc(0.75rem+env(safe-area-inset-bottom))] z-20 overflow-hidden rounded-2xl border bg-background/95 shadow-lg backdrop-blur-sm @4xl:hidden',
				barClass
			)}
		>
			<div
				id="{uid}-sheet"
				hidden={!open}
				class="mx-auto max-h-[50dvh] max-w-3xl overflow-y-auto border-b px-4 py-3 text-sm motion-safe:animate-in motion-safe:duration-150 motion-safe:fade-in-0"
			>
				{@render summary()}
			</div>
			<!-- sul computer resta in colonna col contenuto, non agli estremi dello schermo -->
			<div class="mx-auto flex max-w-3xl items-center gap-3 px-3 py-2">
				<button
					type="button"
					class="flex min-h-11 min-w-0 flex-1 flex-col items-start justify-center rounded-md text-left outline-none focus-visible:ring-3 focus-visible:ring-ring"
					aria-expanded={open}
					aria-controls="{uid}-sheet"
					onclick={() => (open = !open)}
				>
					<span class="flex items-center gap-1 text-xs text-muted-foreground">
						{m.booking_step_confirm()}
						<ChevronUpIcon
							class={cn('size-3.5 motion-safe:transition-transform', !open && 'rotate-180')}
							aria-hidden="true"
						/>
					</span>
					<span class="max-w-full truncate font-semibold tabular-nums">{total}</span>
				</button>
				{@render primary('h-11 shrink-0 px-5')}
			</div>
		</div>
	</form>
</div>
