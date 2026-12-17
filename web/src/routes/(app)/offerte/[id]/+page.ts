import { api, type Schemas, unlessForbidden } from '#lib/api.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params }) => {
	// prezzi, kit e regole non li legge chi vede solo le attività (`offer.read`): la pagina li nasconde
	const [
		detail,
		enrollments,
		types,
		units,
		addons,
		offers,
		prices,
		natures,
		categories,
		plans,
		schedules,
		spaces,
		passRule,
		loanKit,
		kitPending,
		assetCategories,
		seasons,
		membershipTypes,
		teachers
	] = await Promise.all([
		api<Schemas['OfferDetail']>(`/offers/${params.id}`, { fetch }),
		api<Schemas['Enrollment'][]>(`/offers/${params.id}/enrollments`, { fetch }),
		api<Schemas['OfferType'][]>('/offer-types', { fetch }),
		api<Schemas['Unit'][]>('/units', { fetch }),
		api<Schemas['Addon'][]>(`/offers/${params.id}/addons`, { fetch }).catch(
			unlessForbidden([] as Schemas['Addon'][])
		),
		api<Schemas['Offer'][]>('/offers', { fetch }),
		api<Schemas['OfferPrice'][]>(`/offers/${params.id}/prices`, { fetch }).catch(
			unlessForbidden([] as Schemas['OfferPrice'][])
		),
		api<Schemas['RevenueNature'][]>('/revenue-natures', { fetch }).catch(
			unlessForbidden([] as Schemas['RevenueNature'][])
		),
		api<Schemas['RevenueCategory'][]>('/revenue-categories', { fetch }).catch(
			unlessForbidden([] as Schemas['RevenueCategory'][])
		),
		api<Schemas['InstallmentPlan'][]>('/installment-plans', { fetch }).catch(
			unlessForbidden([] as Schemas['InstallmentPlan'][])
		),
		api<Schemas['Schedule'][]>(`/offers/${params.id}/schedules`, { fetch }),
		api<Schemas['Space'][]>('/spaces', { fetch }),
		api<Schemas['PassRule'] | null>(`/offers/${params.id}/pass-rule`, { fetch }).catch(
			unlessForbidden(null)
		),
		api<Schemas['LoanKit'] | null>(`/offers/${params.id}/loan-kit`, { fetch }).catch(
			unlessForbidden(null)
		),
		api<Schemas['KitPending'][]>(`/offers/${params.id}/loan-kit/pending`, { fetch }).catch(
			unlessForbidden([] as Schemas['KitPending'][])
		),
		api<Schemas['AssetCategory'][]>('/asset-categories', { fetch }).catch(
			unlessForbidden([] as Schemas['AssetCategory'][])
		),
		api<Schemas['Season'][]>('/seasons', { fetch }),
		api<Schemas['MembershipType'][]>('/membership-types', { fetch }).catch(
			unlessForbidden([] as Schemas['MembershipType'][])
		),
		api<Schemas['Teacher'][]>(`/offers/${params.id}/teachers`, { fetch })
	]);
	return {
		teachers,
		membershipTypes,
		seasons,
		detail,
		enrollments,
		types,
		units,
		addons,
		offers,
		prices,
		natures,
		categories,
		plans,
		schedules,
		spaces,
		passRule,
		loanKit,
		kitPending,
		assetCategories
	};
};
